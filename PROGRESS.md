# Progress

## 2026-12-20 — Phases 2 and 3 done, most of 4 to 7

Everything below was run, not estimated. Linux numbers come from a 4-core cloud
container with a virtual 1920×1080 screen (Xvfb) and no GPU; Windows CI runs the same
tests on a real desktop with DXGI.

**Works and is tested**
- `cargo test --workspace`: all tests pass (core 34 + 8 property tests, signaling 8,
  media, session 4 test files, desktop 4). `npm run build`, clippy `-D warnings`, fmt,
  `cargo deny check` and `npm audit` are clean.
- Screen capture behind one `Capturer` trait: DXGI Desktop Duplication (Windows, passes
  on the CI runner), X11 + RandR (Linux), xcap (macOS, compiles; not run). Multi-monitor.
- H.264 with OpenH264 tuned for screen content: in-place bitrate changes, on-demand
  keyframes, sliced multi-threaded encoding. 1080p: capture p50 ≈ 8 ms, encode p50
  17.7 ms, decode 6.5 ms (CPU only).
- Live sessions over WebRTC data channels (unordered, no retransmits for video), a
  one-slot newest-frame mailbox so frames never queue, backlog-aware skipping and
  congestion control. Measured end to end, capture → decoded on the viewer:
  **p50 13.7 ms, p95 16.2 ms at 60 fps** (animated 720p); 1080p full-motion video
  reaches 32 fps, p50 36.6 ms, limited by the container's CPU.
- Viewer decodes with WebCodecs in the WebView (1.4 ms per frame in headless Chromium,
  colours verified), letterbox-aware mouse, keyboard by physical key, wheel, full screen,
  monitor picker, quality presets, live stats.
- Standalone: a connection server is built into the app (port 47800), so two computers
  on one network connect with nothing else installed. `wss://` and STUN/TURN for
  internet use are supported when configured.
- Security code: both sides show a 6-digit code derived from both DTLS fingerprints, so
  a man in the middle is visible.
- Clipboard text sync both ways; reconnect grace of 8 s after a network blip.
- Unattended access: persistent device certificate, "Trust this device" on the host,
  "Save this computer" on the viewer, a stable 12-digit access code, Argon2id PIN with
  lockout per device and globally. The viewer only sends the PIN after the host proves
  the saved identity. Tested over the real signaling server.
- Connection history (local, last 200). Opt-in start at sign-in.

**Not built yet (marked in the UI)**
- Windows service for the sign-in screen, lock screen and UAC prompts.
- Hardware encoding (Media Foundation: NVENC / Quick Sync / AMF).
- A public signaling + TURN server (needs the maintainer's approval to deploy); without
  one, internet connections need a self-hosted server or a VPN.
- macOS key mapping, mobile apps (the viewer is WebCodecs-based so it can be reused).


## 2026-12-20 — Auto-update and single-file release

**Works and is tested**
- `cargo test --workspace` (32 tests) and `npm run build` pass; clippy and fmt are clean.
- Auto-update via the Tauri updater plugin: on start-up the app reads `latest.json` from
  the newest GitHub release, verifies the installer signature, installs it (NSIS, passive
  mode) and restarts. Banner shows every step. Settings > Updates has an
  "Install updates automatically" toggle (on by default) and "Check for updates".
- Release workflow: tag `vX.Y.Z` → builds and signs `OpenDesk-Setup.exe`, writes
  `latest.json`, publishes a non-draft release marked latest.

**Needs the maintainer**
- `TAURI_SIGNING_PRIVATE_KEY` must be added as an Actions secret before the first release.
- The updater downloads anonymously, so the repository must be public for installed
  copies to see new releases.
- The Windows build itself only runs in GitHub Actions; first real test is the v0.1.0 tag.


## 2026-12-20 — Phase 1 complete

**Works and is tested**
- `opendesk-core`: 22 unit tests (support codes, PIN hashing, rate limiter, device ids,
  protocol wire format).
- `opendesk-signaling`: 8 integration tests over real WebSockets (pairing, approval,
  rejection, signal forwarding, session full, duplicate host, brute-force lockout, expiry,
  malformed input, disconnect cleanup).
- Desktop app builds and launches. It does real work: persistent device identity and
  name, support codes with expiry, PIN hashing and storage, the unattended-access consent
  flow, theme, and signaling URL setting.

**Not built yet (marked "Planned" in the UI)**
- Screen capture, streaming, remote input, connecting to another computer.
- Announcing support codes to the signaling server (the desktop signaling client).
- Trusted devices, connection history, actual unattended connections.

**Next:** Phase 2, local screen capture.
