# Tasks

## Phase 1 — done
- [x] Evaluate the stack and record risks (docs/TECH_EVALUATION.md)
- [x] Threat model (docs/THREAT_MODEL.md)
- [x] Architecture (ARCHITECTURE.md)
- [x] Cargo workspace: core, signaling server, desktop app
- [x] Core: support codes, PIN hashing (Argon2id), attempt limiter, device id, protocol v1
- [x] Signaling server: host/join/approve/signal/leave, rate limiting, expiry, size caps
- [x] Integration tests for the signaling server
- [x] Desktop shell: navigation, light/dark/system themes, device naming, support code
      generation with countdown, PIN set/change/remove, unattended consent flow, signaling URL
- [x] Docker Compose (signaling + coturn + Caddy TLS)
- [x] CI, release and Pages workflows; issue and PR templates
- [x] GitHub Pages site

## Auto-update — done
- [x] Tauri updater + process plugins, signed update artifacts
- [x] Start-up check, visible banner, Settings toggle and manual check
- [x] Release workflow: single `OpenDesk-Setup.exe`, `latest.json`, signature, checksums
- [x] Maintainer: add `TAURI_SIGNING_PRIVATE_KEY` secret, make the repo public; v0.1.0 published
- [ ] Authenticode code signing so SmartScreen stops warning (Phase 8)

## Phases 2–3 — done
- [x] Capture: DXGI Desktop Duplication, X11, xcap; monitor enumeration and picker
- [x] H.264 encode/decode (OpenH264), benchmarks in CI
- [x] WebRTC sessions, video framing and reassembly, input injection, view-only, full screen
- [x] Built-in connection server for local networks; host approval dialog; red sharing bar
- [x] End-to-end latency test (p50 13.7 ms at 60 fps)

## Phases 4–7 — done so far
- [x] Signaling client with `wss://`, STUN/TURN settings
- [x] Security code from both DTLS fingerprints; persistent device certificate
- [x] Trusted devices, saved computers, unattended access with PIN and lockout
- [x] Connection history; opt-in start at sign-in
- [x] Clipboard sync, congestion control, quality presets, reconnect grace
- [x] Property tests for every parser; `cargo deny` and `npm audit` in CI

## Next
- [ ] Hardware encoding via Media Foundation (Phase 6), measured against OpenH264
- [ ] Windows service so unattended access reaches the lock screen and UAC (Phase 5)
- [ ] Public signaling + TURN server (maintainer approval needed)
- [ ] Two-PC test on real hardware: LAN and internet, latency numbers in PROGRESS.md
- [ ] Audio, file transfer
- [ ] Mobile viewer (Tauri 2 Android/iOS, same WebCodecs viewer)
- [ ] Authenticode code signing so SmartScreen stops warning (Phase 8)
- [ ] Trust `X-Forwarded-For` only from a configured proxy (signaling)
- [ ] Per-IP connection cap in the signaling server
- [ ] Desktop app icon and branding
