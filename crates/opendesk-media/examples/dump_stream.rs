//! Writes a short encoded test stream in the viewer's wire framing
//! (`[flags][timestamp u64 BE][access unit]`, each prefixed by a u32 BE length), for
//! testing the WebCodecs decoder in a browser.
use opendesk_media::{
    codec::{EncoderSettings, H264Encoder},
    Frame,
};
use std::io::Write;
fn main() {
    let path = std::env::args().nth(1).expect("output path");
    let mut out = std::fs::File::create(path).unwrap();
    let mut enc = H264Encoder::new(EncoderSettings::default()).unwrap();
    let (w, h) = (640u32, 360u32);
    for n in 0..30u32 {
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                // Left half red, right half blue, with a moving white bar.
                let bar = (x + n * 10) % 160 < 20;
                let (r, g, b) = if bar {
                    (255, 255, 255)
                } else if x < w / 2 {
                    (220, 20, 20)
                } else {
                    (20, 20, 220)
                };
                px[i..i + 4].copy_from_slice(&[b, g, r, 255]);
            }
        }
        let f = enc.encode(Frame::new(w, h, px)).unwrap();
        let mut rec = vec![f.keyframe as u8];
        rec.extend_from_slice(&(n as u64 * 16_666).to_be_bytes());
        rec.extend_from_slice(&f.data);
        out.write_all(&(rec.len() as u32).to_be_bytes()).unwrap();
        out.write_all(&rec).unwrap();
    }
}
