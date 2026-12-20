use openh264::formats::{BgraSliceU8, YUVBuffer};
use std::time::Instant;
fn main() {
    let (w, h) = (1920usize, 1080usize);
    let px: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
    let mut yuv = YUVBuffer::new(w, h);
    let t = Instant::now();
    for _ in 0..50 {
        yuv.read_bgra8(BgraSliceU8::new(&px, (w, h)));
    }
    println!(
        "bgra->i420 1080p: {:.2} ms",
        t.elapsed().as_secs_f64() * 1000.0 / 50.0
    );
}
