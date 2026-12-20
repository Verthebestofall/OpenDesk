//! Measures the host-side pipeline on the real screen: capture, BGRA->I420 + H.264
//! encode, and software decode. Prints percentiles so runs can be compared.
//!
//!     cargo run --release -p opendesk-media --example pipeline_bench -- [frames]

use opendesk_media::{
    capture,
    codec::{EncoderSettings, H264Decoder, H264Encoder},
};
use std::time::{Duration, Instant};

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    let mon = capture::monitors().expect("monitors").remove(0);
    println!("monitor: {} {}x{}", mon.name, mon.width, mon.height);
    let mut cap = capture::open(mon.id).expect("open");
    let mut enc = H264Encoder::new(EncoderSettings::default()).expect("encoder");
    let mut dec = H264Decoder::new().expect("decoder");
    let (mut cap_ms, mut enc_ms, mut dec_ms, mut bytes) = (vec![], vec![], vec![], vec![]);
    let mut first = None;
    let start = Instant::now();
    while enc_ms.len() < n {
        let t = Instant::now();
        let Some(frame) = cap.next_frame(Duration::from_millis(16)).expect("capture") else {
            // Static screen: force work anyway so the encoder is measured.
            if first.is_none() {
                continue;
            }
            let f: &opendesk_media::Frame = first.as_ref().unwrap();
            let mut f = f.clone();
            f.captured_at = Instant::now();
            run(&mut enc, &mut dec, f, &mut enc_ms, &mut dec_ms, &mut bytes);
            continue;
        };
        cap_ms.push(t.elapsed().as_secs_f64() * 1000.0);
        if first.is_none() {
            first = Some(frame.clone());
        }
        run(
            &mut enc,
            &mut dec,
            frame,
            &mut enc_ms,
            &mut dec_ms,
            &mut bytes,
        );
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "frames: {n} in {secs:.2}s ({:.1} fps through the whole loop)",
        n as f64 / secs
    );
    if !cap_ms.is_empty() {
        println!(
            "capture ms   p50 {:6.2}  p95 {:6.2}  ({} changed frames)",
            pct(&mut cap_ms.clone(), 0.5),
            pct(&mut cap_ms, 0.95),
            cap_ms.len()
        );
    }
    println!(
        "encode ms    p50 {:6.2}  p95 {:6.2}",
        pct(&mut enc_ms.clone(), 0.5),
        pct(&mut enc_ms, 0.95)
    );
    println!(
        "decode ms    p50 {:6.2}  p95 {:6.2}",
        pct(&mut dec_ms.clone(), 0.5),
        pct(&mut dec_ms, 0.95)
    );
    let kb: Vec<f64> = bytes.iter().map(|b| *b as f64 / 1024.0).collect();
    println!(
        "frame KiB    first {:.1}  p50 {:.1}  max {:.1}",
        kb[0],
        pct(&mut kb.clone(), 0.5),
        pct(&mut kb.clone(), 1.0)
    );
}

fn run(
    enc: &mut H264Encoder,
    dec: &mut H264Decoder,
    f: opendesk_media::Frame,
    e: &mut Vec<f64>,
    d: &mut Vec<f64>,
    b: &mut Vec<usize>,
) {
    let out = enc.encode(f).expect("encode");
    e.push(out.encode_time.as_secs_f64() * 1000.0);
    b.push(out.data.len());
    if out.data.is_empty() {
        return;
    }
    let t = Instant::now();
    dec.decode(&out.data).expect("decode");
    d.push(t.elapsed().as_secs_f64() * 1000.0);
}
