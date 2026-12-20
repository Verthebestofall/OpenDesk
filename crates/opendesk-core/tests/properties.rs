//! Property tests: everything that parses bytes from the other computer or the
//! network is fed random and adversarial input. Nothing may panic, and valid input
//! must round-trip exactly.

use opendesk_core::{
    protocol::{ClientMessage, ServerMessage},
    session::{Control, InputEvent, MouseButton},
    video::{packetize, ChunkHeader, Reassembler, HEADER_LEN},
};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn chunk_header_parse_never_panics(b in proptest::collection::vec(any::<u8>(), 0..64)) {
        let _ = ChunkHeader::parse(&b);
    }

    #[test]
    fn chunk_header_round_trips(frame_id: u32, count in 1u16..=4096, idx: u16, key: bool, ts: u64) {
        let h = ChunkHeader { frame_id, index: idx % count, count, keyframe: key, timestamp_us: ts };
        let mut out = Vec::new();
        h.write(&mut out);
        prop_assert_eq!(out.len(), HEADER_LEN);
        let (back, rest) = ChunkHeader::parse(&out).unwrap();
        prop_assert_eq!(back, h);
        prop_assert!(rest.is_empty());
    }

    /// Random packets, including well-formed headers with hostile ids and counts.
    #[test]
    fn reassembler_survives_garbage(
        packets in proptest::collection::vec(
            prop_oneof![
                proptest::collection::vec(any::<u8>(), 0..200),
                (any::<u32>(), any::<u16>(), 1u16..5000, any::<bool>(),
                 proptest::collection::vec(any::<u8>(), 0..64))
                    .prop_map(|(id, i, c, k, p)| {
                        let mut v = Vec::new();
                        ChunkHeader { frame_id: id, index: i % c, count: c, keyframe: k, timestamp_us: 0 }
                            .write(&mut v);
                        v.extend(p);
                        v
                    }),
            ],
            0..200,
        )
    ) {
        let mut r = Reassembler::new();
        for p in &packets {
            let _ = r.push(p);
        }
    }

}

proptest! {
    // Big inputs: fewer cases keep the debug-build run short.
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// Any frame, chunks delivered in any order, comes out byte-identical.
    #[test]
    fn frames_survive_reordering(
        data in proptest::collection::vec(any::<u8>(), 1..120_000),
        seed: u64,
        frame_id in 0u32..1_000_000,
        ts: u64,
    ) {
        let mut chunks = packetize(frame_id, true, ts, &data);
        // Deterministic shuffle from the seed.
        let mut s = seed | 1;
        for i in (1..chunks.len()).rev() {
            s ^= s << 13; s ^= s >> 7; s ^= s << 17;
            chunks.swap(i, (s % (i as u64 + 1)) as usize);
        }
        let mut r = Reassembler::new();
        let mut got = None;
        for c in &chunks {
            if let Some(f) = r.push(c).frame {
                prop_assert!(got.is_none(), "one frame in, one frame out");
                got = Some(f);
            }
        }
        let f = got.expect("frame completes");
        prop_assert_eq!(f.frame_id, frame_id);
        prop_assert_eq!(f.timestamp_us, ts);
        prop_assert!(f.keyframe);
        prop_assert_eq!(f.data, data);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn control_decode_never_panics(b in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = Control::decode(&b);
    }

    #[test]
    fn control_decode_of_json_like_text_never_panics(s in r#"\{"type":"[a-z_]{0,12}"(,"[a-z_]{1,8}":("[^"]{0,8}"|-?[0-9]{1,20}(\.[0-9]+)?|true|null|\[\]|\{\}))*\}"#) {
        if let Some(c) = Control::decode(s.as_bytes()) {
            // Whatever decodes must re-encode and decode to the same thing.
            prop_assert_eq!(Control::decode(&c.encode()), Some(c));
        }
    }

    #[test]
    fn input_round_trips(x in -1e6f32..1e6, y in -1e6f32..1e6, code in "[A-Za-z0-9]{1,16}", down: bool, b in 0usize..5) {
        let button = [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward][b];
        for ev in [
            InputEvent::MouseMove { x, y },
            InputEvent::MouseButton { button, down },
            InputEvent::Key { code: code.clone(), down },
            InputEvent::Wheel { dx: x / 1e4, dy: y / 1e4 },
        ] {
            let c = Control::Input { event: ev };
            prop_assert_eq!(Control::decode(&c.encode()), Some(c));
        }
    }

    #[test]
    fn signaling_messages_never_panic(s in "\\PC{0,256}") {
        let _ = serde_json::from_str::<ClientMessage>(&s);
        let _ = serde_json::from_str::<ServerMessage>(&s);
    }
}
