//! Captures the real screen. Runs on Windows CI (DXGI) and on Linux under Xvfb.
//! Without any display (a headless Linux box) it reports why and passes, because there
//! is nothing to capture; set OPENDESK_REQUIRE_DISPLAY=1 to make that a failure.

use opendesk_media::capture;
use std::time::Duration;

#[test]
fn captures_the_primary_monitor() {
    let monitors = match capture::monitors() {
        Ok(m) if !m.is_empty() => m,
        other => {
            assert!(
                std::env::var_os("OPENDESK_REQUIRE_DISPLAY").is_none(),
                "no display to capture: {other:?}"
            );
            eprintln!("skipping: no display ({other:?})");
            return;
        }
    };
    let primary = &monitors[0];
    assert!(primary.width > 0 && primary.height > 0);
    let mut cap = capture::open(primary.id).expect("open capturer");
    // DXGI only reports a frame when something changed; the first call always has one.
    let mut frame = None;
    for _ in 0..20 {
        if let Some(f) = cap.next_frame(Duration::from_millis(100)).expect("capture") {
            frame = Some(f);
            break;
        }
    }
    let f = frame.expect("a frame within 2 s");
    assert_eq!((f.width, f.height), (primary.width, primary.height));
    assert_eq!(f.bgra.len(), (f.width * f.height * 4) as usize);
}
