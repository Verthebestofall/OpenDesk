use opendesk_core::{
    pin,
    ratelimit::{AttemptLimiter, LimiterConfig},
    unattended::{authorize, TrustedDevice, UnattendedPolicy},
};
use opendesk_session::{
    auth::{host_auth, viewer_auth},
    peer::{generate_identity, IceConfig, Peer, PendingOffer},
};
use std::time::Instant;

async fn pair(viewer_ice: &IceConfig) -> (Peer, Peer) {
    let (po, offer) = PendingOffer::new(viewer_ice).await.unwrap();
    let (pa, answer) = Peer::answer(&IceConfig::default(), offer).await.unwrap();
    let (v, h) = tokio::join!(po.accept(answer), pa.connected());
    (v.unwrap(), h.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn trusted_device_with_right_pin_gets_in_others_do_not() {
    let hash = pin::hash("482913").unwrap();
    let trusted_ice = IceConfig {
        identity_pem: Some(generate_identity().unwrap()),
        ..Default::default()
    };

    // Learn the trusted device's fingerprint the way the app does: from a session.
    let (v, h) = pair(&trusted_ice).await;
    let trusted = vec![TrustedDevice {
        name: "Laptop".into(),
        fingerprint: h.remote_fingerprint().into(),
        added_ms: 0,
    }];
    v.close().await;
    h.close().await;

    let policy = UnattendedPolicy {
        enabled: true,
        pin_hash: Some(&hash),
        trusted: &trusted,
    };
    let mut limiter = AttemptLimiter::new(LimiterConfig::default());
    for (ice, pin_attempt, expect_ok) in [
        (trusted_ice.clone(), "482913", true),
        (trusted_ice.clone(), "000000", false),
        (IceConfig::default(), "482913", false), // right PIN, unknown device
    ] {
        let (mut v, mut h) = pair(&ice).await;
        let viewer = tokio::spawn(async move {
            let r = viewer_auth(&mut v, pin_attempt).await;
            (r, v)
        });
        let host_result = host_auth(&mut h, |fp, p| {
            authorize(&policy, fp, p, &mut limiter, Instant::now()).map_err(|e| e.to_string())
        })
        .await;
        let (viewer_result, _v) = viewer.await.unwrap();
        assert_eq!(host_result.is_ok(), expect_ok, "{host_result:?}");
        assert_eq!(viewer_result.is_ok(), expect_ok, "{viewer_result:?}");
        if !expect_ok {
            assert!(!viewer_result.unwrap_err().is_empty(), "viewer is told why");
        }
    }
}
