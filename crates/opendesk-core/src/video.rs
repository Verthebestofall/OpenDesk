//! Video framing over an unreliable, unordered data channel.
//!
//! Each encoded frame is split into chunks small enough for one SCTP message. Chunks
//! may arrive out of order or not at all. The [`Reassembler`] rebuilds frames, drops
//! late or incomplete ones instead of waiting (waiting is what adds latency), and says
//! when it needs a keyframe to recover from a loss.

pub const CHUNK_PAYLOAD: usize = 16 * 1024;
pub const HEADER_LEN: usize = 18;
const MAGIC: u8 = b'V';
const FLAG_KEY: u8 = 1;
/// Frames still incomplete this far behind the newest one are given up on.
const MAX_IN_FLIGHT: u32 = 8;
/// Rejects absurd chunk counts before allocating (a 64 MiB frame).
const MAX_CHUNKS: u16 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkHeader {
    pub frame_id: u32,
    pub index: u16,
    pub count: u16,
    pub keyframe: bool,
    /// Host clock, microseconds. Lets the viewer measure jitter, and same-machine
    /// tests measure end-to-end latency.
    pub timestamp_us: u64,
}

impl ChunkHeader {
    pub fn write(&self, out: &mut Vec<u8>) {
        out.push(MAGIC);
        out.push(if self.keyframe { FLAG_KEY } else { 0 });
        out.extend_from_slice(&self.frame_id.to_be_bytes());
        out.extend_from_slice(&self.index.to_be_bytes());
        out.extend_from_slice(&self.count.to_be_bytes());
        out.extend_from_slice(&self.timestamp_us.to_be_bytes());
    }

    pub fn parse(b: &[u8]) -> Option<(ChunkHeader, &[u8])> {
        if b.len() < HEADER_LEN || b[0] != MAGIC {
            return None;
        }
        let h = ChunkHeader {
            keyframe: b[1] & FLAG_KEY != 0,
            frame_id: u32::from_be_bytes(b[2..6].try_into().ok()?),
            index: u16::from_be_bytes(b[6..8].try_into().ok()?),
            count: u16::from_be_bytes(b[8..10].try_into().ok()?),
            timestamp_us: u64::from_be_bytes(b[10..18].try_into().ok()?),
        };
        if h.count == 0 || h.count > MAX_CHUNKS || h.index >= h.count {
            return None;
        }
        Some((h, &b[HEADER_LEN..]))
    }
}

/// Splits one encoded frame into wire chunks.
pub fn packetize(frame_id: u32, keyframe: bool, timestamp_us: u64, data: &[u8]) -> Vec<Vec<u8>> {
    let pieces: Vec<&[u8]> = if data.is_empty() {
        vec![&[]]
    } else {
        data.chunks(CHUNK_PAYLOAD).collect()
    };
    let count = pieces.len() as u16;
    pieces
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let mut out = Vec::with_capacity(HEADER_LEN + p.len());
            ChunkHeader {
                frame_id,
                index: i as u16,
                count,
                keyframe,
                timestamp_us,
            }
            .write(&mut out);
            out.extend_from_slice(p);
            out
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompleteFrame {
    pub frame_id: u32,
    pub keyframe: bool,
    pub timestamp_us: u64,
    pub data: Vec<u8>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub frame: Option<CompleteFrame>,
    /// A frame was lost; ask the host for a keyframe.
    pub need_keyframe: bool,
}

struct Partial {
    frame_id: u32,
    keyframe: bool,
    timestamp_us: u64,
    chunks: Vec<Option<Vec<u8>>>,
    have: u16,
}

#[derive(Default)]
pub struct Reassembler {
    partial: Vec<Partial>,
    last_emitted: Option<u32>,
    /// After a loss, delta frames are useless until the next keyframe.
    waiting_for_key: bool,
    pub frames_dropped: u64,
}

impl Reassembler {
    pub fn new() -> Self {
        Reassembler {
            waiting_for_key: true,
            ..Default::default()
        }
    }

    pub fn push(&mut self, packet: &[u8]) -> Output {
        let mut out = Output::default();
        let Some((h, payload)) = ChunkHeader::parse(packet) else {
            return out;
        };
        if self.last_emitted.is_some_and(|l| h.frame_id <= l) {
            return out; // late duplicate or a frame we already skipped past
        }
        let idx = match self.partial.iter().position(|p| p.frame_id == h.frame_id) {
            Some(i) => i,
            None => {
                self.partial.push(Partial {
                    frame_id: h.frame_id,
                    keyframe: h.keyframe,
                    timestamp_us: h.timestamp_us,
                    chunks: vec![None; h.count as usize],
                    have: 0,
                });
                self.partial.len() - 1
            }
        };
        let p = &mut self.partial[idx];
        if p.chunks.len() != h.count as usize {
            return out; // inconsistent sender
        }
        if p.chunks[h.index as usize].is_none() {
            p.chunks[h.index as usize] = Some(payload.to_vec());
            p.have += 1;
        }
        // Give up on frames far behind the newest one seen.
        let newest = self
            .partial
            .iter()
            .map(|p| p.frame_id)
            .max()
            .unwrap_or(h.frame_id);
        let before = self.partial.len();
        self.partial.retain(|p| newest - p.frame_id < MAX_IN_FLIGHT);
        if self.partial.len() < before {
            self.frames_dropped += (before - self.partial.len()) as u64;
            out.need_keyframe |= self.mark_loss();
        }
        let Some(i) = self
            .partial
            .iter()
            .position(|p| p.have as usize == p.chunks.len())
        else {
            return out;
        };
        let p = self.partial.swap_remove(i);
        // Anything older that is still incomplete can no longer be shown in order.
        let older = self
            .partial
            .iter()
            .filter(|o| o.frame_id < p.frame_id)
            .count();
        if older > 0 {
            self.frames_dropped += older as u64;
            self.partial.retain(|o| o.frame_id > p.frame_id);
            if !p.keyframe {
                out.need_keyframe |= self.mark_loss();
            }
        }
        let gap = self.last_emitted.is_some_and(|l| p.frame_id != l + 1);
        self.last_emitted = Some(p.frame_id);
        if p.keyframe {
            self.waiting_for_key = false;
        } else if gap || self.waiting_for_key {
            // Delta frame with a missing predecessor would decode to garbage.
            self.frames_dropped += 1;
            out.need_keyframe |= self.mark_loss();
            return out;
        }
        out.frame = Some(CompleteFrame {
            frame_id: p.frame_id,
            keyframe: p.keyframe,
            timestamp_us: p.timestamp_us,
            data: p.chunks.into_iter().flatten().flatten().collect(),
        });
        out
    }

    /// Returns true the first time a loss is seen since the last keyframe, so the
    /// caller sends one keyframe request rather than one per lost chunk.
    fn mark_loss(&mut self) -> bool {
        let first = !self.waiting_for_key;
        self.waiting_for_key = true;
        first
    }

    pub fn waiting_for_keyframe(&self) -> bool {
        self.waiting_for_key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(len: usize, seed: u8) -> Vec<u8> {
        (0..len)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    #[test]
    fn header_round_trips_and_rejects_garbage() {
        let h = ChunkHeader {
            frame_id: 7,
            index: 2,
            count: 3,
            keyframe: true,
            timestamp_us: 99,
        };
        let mut b = Vec::new();
        h.write(&mut b);
        b.extend_from_slice(b"xyz");
        assert_eq!(ChunkHeader::parse(&b), Some((h, &b"xyz"[..])));
        assert!(ChunkHeader::parse(&b[..10]).is_none());
        let mut bad = b.clone();
        bad[6..8].copy_from_slice(&5u16.to_be_bytes()); // index >= count
        assert!(ChunkHeader::parse(&bad).is_none());
        bad[0] = b'X';
        assert!(ChunkHeader::parse(&bad).is_none());
    }

    #[test]
    fn reassembles_out_of_order_chunks() {
        let data = frame(CHUNK_PAYLOAD * 2 + 100, 1);
        let mut chunks = packetize(0, true, 5, &data);
        assert_eq!(chunks.len(), 3);
        chunks.reverse();
        let mut r = Reassembler::new();
        assert_eq!(r.push(&chunks[0]).frame, None);
        assert_eq!(r.push(&chunks[1]).frame, None);
        let f = r.push(&chunks[2]).frame.expect("complete");
        assert_eq!(f.data, data);
        assert!(f.keyframe);
        assert_eq!(f.timestamp_us, 5);
    }

    #[test]
    fn deltas_before_the_first_keyframe_are_dropped() {
        let mut r = Reassembler::new();
        let out = r.push(&packetize(0, false, 0, b"p")[0]);
        assert_eq!(out.frame, None);
        assert!(r.waiting_for_keyframe());
        assert!(r.push(&packetize(1, true, 0, b"k")[0]).frame.is_some());
        assert!(r.push(&packetize(2, false, 0, b"p")[0]).frame.is_some());
    }

    #[test]
    fn a_lost_chunk_drops_the_frame_and_requests_one_keyframe() {
        let mut r = Reassembler::new();
        assert!(r.push(&packetize(0, true, 0, b"k")[0]).frame.is_some());
        let lossy = packetize(1, false, 0, &frame(CHUNK_PAYLOAD + 1, 2));
        r.push(&lossy[0]); // second chunk never arrives
        let out = r.push(&packetize(2, false, 0, b"p")[0]);
        assert_eq!(out.frame, None, "frame 2 depends on the lost frame 1");
        assert!(out.need_keyframe);
        // More deltas: still dropped, but no repeated keyframe request.
        let out = r.push(&packetize(3, false, 0, b"p")[0]);
        assert_eq!(out, Output::default());
        // The keyframe recovers the stream.
        assert!(r.push(&packetize(4, true, 0, b"k")[0]).frame.is_some());
        assert!(r.push(&packetize(5, false, 0, b"p")[0]).frame.is_some());
        assert_eq!(r.frames_dropped, 3);
    }

    #[test]
    fn late_and_duplicate_chunks_are_ignored() {
        let mut r = Reassembler::new();
        let k = packetize(10, true, 0, b"k");
        assert!(r.push(&k[0]).frame.is_some());
        assert_eq!(r.push(&k[0]), Output::default());
        assert_eq!(r.push(&packetize(9, true, 0, b"old")[0]), Output::default());
    }

    #[test]
    fn stale_partials_are_bounded() {
        let mut r = Reassembler::new();
        for id in 0..100u32 {
            r.push(&packetize(id, true, 0, &frame(CHUNK_PAYLOAD + 1, 0))[0]);
        }
        assert!(r.partial.len() <= MAX_IN_FLIGHT as usize);
    }
}
