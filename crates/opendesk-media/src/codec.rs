//! H.264 encode and decode with OpenH264, tuned for interactive screen sharing:
//! screen-content mode, no B-frames, one access unit per captured frame, and
//! keyframes only on demand (when a viewer joins or reports loss).

use crate::Frame;
use openh264::{
    decoder::Decoder,
    encoder::{
        BitRate, Complexity, Encoder, EncoderConfig, FrameRate, FrameType, IntraFramePeriod,
        RateControlMode, SpsPpsStrategy, UsageType,
    },
    formats::{BgraSliceU8, YUVBuffer, YUVSource},
    OpenH264API,
};
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
#[error("codec error: {0}")]
pub struct CodecError(String);

fn err(e: impl std::fmt::Display) -> CodecError {
    CodecError(e.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncoderSettings {
    pub bitrate_bps: u32,
    pub max_fps: f32,
}

impl Default for EncoderSettings {
    fn default() -> Self {
        EncoderSettings {
            bitrate_bps: 8_000_000,
            max_fps: 60.0,
        }
    }
}

/// One encoded frame: an H.264 Annex-B access unit. Empty `data` means rate control
/// skipped the frame and there is nothing to send.
#[derive(Debug, Clone)]
pub struct EncodedFrame {
    pub data: Vec<u8>,
    pub keyframe: bool,
    pub width: u32,
    pub height: u32,
    /// Time spent converting and encoding this frame.
    pub encode_time: Duration,
    pub captured_at: Instant,
}

pub struct H264Encoder {
    inner: Encoder,
    yuv: Option<YUVBuffer>,
    settings: EncoderSettings,
    force_key: bool,
}

const SLICE: u32 = 24_000;
fn config(s: EncoderSettings) -> EncoderConfig {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .min(4) as u16;
    EncoderConfig::new()
        .usage_type(UsageType::ScreenContentRealTime)
        .rate_control_mode(RateControlMode::Bitrate)
        .bitrate(BitRate::from_bps(s.bitrate_bps))
        .max_frame_rate(FrameRate::from_hz(s.max_fps))
        .complexity(Complexity::Low)
        .adaptive_quantization(false)
        .background_detection(false)
        // Lets rate control drop a frame rather than overshoot the bitrate and queue up
        // latency in the network. Skipped frames come back with empty `data`.
        .skip_frames(true)
        .intra_frame_period(IntraFramePeriod::from_num_frames(0))
        .sps_pps_strategy(SpsPpsStrategy::ConstantId)
        .num_threads(threads)
        .max_slice_len(SLICE)
}

impl H264Encoder {
    pub fn new(settings: EncoderSettings) -> Result<Self, CodecError> {
        let inner =
            Encoder::with_api_config(OpenH264API::from_source(), config(settings)).map_err(err)?;
        Ok(H264Encoder {
            inner,
            yuv: None,
            settings,
            force_key: true,
        })
    }

    pub fn settings(&self) -> EncoderSettings {
        self.settings
    }

    /// Changes the target bitrate in place, without a keyframe. Used by congestion
    /// control, which adjusts it every second.
    pub fn set_bitrate(&mut self, bps: u32) -> Result<(), CodecError> {
        if bps == self.settings.bitrate_bps {
            return Ok(());
        }
        let mut info = openh264_sys2::SBitrateInfo {
            iLayer: openh264_sys2::SPATIAL_LAYER_ALL,
            iBitrate: bps as i32,
        };
        // SAFETY: the encoder pointer is valid for the life of `self.inner`, and
        // ENCODER_OPTION_BITRATE takes a pointer to an SBitrateInfo, as passed.
        let rc = unsafe {
            self.inner.raw_api().set_option(
                openh264_sys2::ENCODER_OPTION_BITRATE,
                (&mut info as *mut openh264_sys2::SBitrateInfo).cast(),
            )
        };
        if rc != 0 {
            return Err(CodecError(format!("set bitrate failed ({rc})")));
        }
        self.settings.bitrate_bps = bps;
        Ok(())
    }

    /// Changes bitrate or frame rate. Rebuilds the encoder, so the next frame is a keyframe.
    pub fn reconfigure(&mut self, settings: EncoderSettings) -> Result<(), CodecError> {
        if settings != self.settings {
            *self = H264Encoder::new(settings)?;
        }
        Ok(())
    }

    /// The next encoded frame will be a keyframe (IDR), decodable on its own.
    pub fn request_keyframe(&mut self) {
        self.force_key = true;
    }

    pub fn encode(&mut self, frame: Frame) -> Result<EncodedFrame, CodecError> {
        let start = Instant::now();
        let frame = frame.to_even();
        let (w, h) = (frame.width as usize, frame.height as usize);
        let src = BgraSliceU8::new(&frame.bgra, (w, h));
        match &mut self.yuv {
            Some(buf) if buf.dimensions() == (w, h) => buf.read_bgra8(src),
            slot => *slot = Some(YUVBuffer::from_bgra8_source(src)),
        }
        let wanted_key = std::mem::take(&mut self.force_key);
        if wanted_key {
            self.inner.force_intra_frame();
        }
        let yuv = self.yuv.as_ref().expect("yuv buffer set above");
        let bits = self.inner.encode(yuv).map_err(err)?;
        let keyframe = matches!(bits.frame_type(), FrameType::IDR | FrameType::I);
        let skipped = matches!(bits.frame_type(), FrameType::Skip);
        // Rate control dropped the frame; if it was meant to be a keyframe, retry next time.
        self.force_key |= skipped && wanted_key;
        Ok(EncodedFrame {
            data: if skipped { Vec::new() } else { bits.to_vec() },
            keyframe,
            width: frame.width,
            height: frame.height,
            encode_time: start.elapsed(),
            captured_at: frame.captured_at,
        })
    }
}

/// Software decoder. The desktop viewer decodes in the WebView with WebCodecs (hardware
/// accelerated); this one is for tests, benchmarks and platforms without WebCodecs.
pub struct H264Decoder {
    inner: Decoder,
}

pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl H264Decoder {
    pub fn new() -> Result<Self, CodecError> {
        Ok(H264Decoder {
            inner: Decoder::new().map_err(err)?,
        })
    }

    pub fn decode(&mut self, au: &[u8]) -> Result<Option<DecodedFrame>, CodecError> {
        let Some(yuv) = self.inner.decode(au).map_err(err)? else {
            return Ok(None);
        };
        let (w, h) = yuv.dimensions();
        let mut rgba = vec![0; w * h * 4];
        yuv.write_rgba8(&mut rgba);
        Ok(Some(DecodedFrame {
            width: w as u32,
            height: h as u32,
            rgba,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(w: u32, h: u32, shift: u32) -> Frame {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let v = (((x + shift) / 16 + y / 16) % 2) as u8 * 200 + 20;
                px.extend_from_slice(&[v, v / 2, 255 - v, 255]);
            }
        }
        Frame::new(w, h, px)
    }

    #[test]
    fn first_frame_is_a_keyframe_and_round_trips() {
        let mut enc = H264Encoder::new(EncoderSettings::default()).unwrap();
        let mut dec = H264Decoder::new().unwrap();
        let f = enc.encode(pattern(320, 240, 0)).unwrap();
        assert!(f.keyframe);
        assert!(f.data.starts_with(&[0, 0, 0, 1]) || f.data.starts_with(&[0, 0, 1]));
        let out = dec.decode(&f.data).unwrap().expect("a decoded picture");
        assert_eq!((out.width, out.height), (320, 240));
        // Checkerboard survives: a dark cell and a light cell stay distinguishable.
        let px = |x: usize, y: usize| out.rgba[(y * 320 + x) * 4 + 2] as i32;
        assert!(
            (px(4, 4) - px(20, 4)).abs() > 100,
            "{} vs {}",
            px(4, 4),
            px(20, 4)
        );
    }

    #[test]
    fn later_frames_are_delta_frames_until_a_keyframe_is_requested() {
        let mut enc = H264Encoder::new(EncoderSettings::default()).unwrap();
        let mut dec = H264Decoder::new().unwrap();
        let k = enc.encode(pattern(320, 240, 0)).unwrap();
        dec.decode(&k.data).unwrap();
        let p = enc.encode(pattern(320, 240, 4)).unwrap();
        assert!(!p.keyframe);
        assert!(p.data.len() < k.data.len());
        assert!(dec.decode(&p.data).unwrap().is_some());
        enc.request_keyframe();
        assert!(enc.encode(pattern(320, 240, 8)).unwrap().keyframe);
    }

    #[test]
    fn bitrate_changes_in_place_and_takes_effect() {
        let mut enc = H264Encoder::new(EncoderSettings {
            bitrate_bps: 20_000_000,
            max_fps: 30.0,
        })
        .unwrap();
        let size = |enc: &mut H264Encoder, from: u32| -> usize {
            (from..from + 30)
                .map(|i| enc.encode(pattern(640, 360, i * 7)).unwrap().data.len())
                .sum()
        };
        let high = size(&mut enc, 0);
        enc.set_bitrate(500_000).unwrap();
        let low = size(&mut enc, 30);
        assert!(low * 2 < high, "low {low} vs high {high}");
        // No keyframe was forced by the change.
        assert!(!enc.encode(pattern(640, 360, 999)).unwrap().keyframe);
    }

    #[test]
    fn handles_odd_sizes_and_resolution_changes() {
        let mut enc = H264Encoder::new(EncoderSettings::default()).unwrap();
        let a = enc.encode(pattern(321, 241, 0)).unwrap();
        assert_eq!((a.width, a.height), (320, 240));
        enc.request_keyframe();
        let b = enc.encode(pattern(640, 360, 0)).unwrap();
        assert_eq!((b.width, b.height), (640, 360));
        let out = H264Decoder::new()
            .unwrap()
            .decode(&b.data)
            .unwrap()
            .unwrap();
        assert_eq!((out.width, out.height), (640, 360));
    }
}
