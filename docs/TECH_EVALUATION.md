# Technology Evaluation (Phase 1)

| Area | Choice | Verdict and reasoning | Alternatives considered |
| --- | --- | --- | --- |
| Core | Rust | **Adopt.** Memory safety for network-facing code; good Windows API bindings (`windows` crate) | C++ (unsafe), Go (weaker native interop) |
| Desktop UI | Tauri 2 + React + TypeScript | **Adopt.** ~10 MB installer, uses the system WebView2, Rust backend in-process. Users never see a browser | Electron (150 MB+), egui/Slint (less polished UI) |
| Capture | DXGI Desktop Duplication | **Adopt.** GPU-side, dirty rectangles, per-monitor. Windows.Graphics.Capture as a fallback (draws a yellow border on some versions) | GDI BitBlt (slow) |
| Encoding | Media Foundation H.264 (hardware) + `openh264` (software fallback) | **Adopt, with risk.** MF gives NVENC/QSV/AMF through one API. openh264's Cisco binary licence covers patent royalties only when the binary is downloaded from Cisco at runtime | VP8/VP9 via libvpx (royalty-free, slower) as a later option |
| Transport | WebRTC via `webrtc-rs` | **Adopt, with risk.** Handles ICE, STUN/TURN, DTLS-SRTP and data channels. Risk: less battle-tested than libwebrtc. Mitigation: keep transport behind a trait; libwebrtc bindings as plan B | Custom QUIC (would mean reinventing NAT traversal) |
| NAT traversal | coturn | **Adopt.** Standard, self-hostable, in Docker Compose | — |
| Signaling | Rust + axum WebSocket | **Adopted and built.** Shares types with the client | Node.js |
| Storage | JSON now, SQLite (`rusqlite`, bundled) from Phase 5 | **Adjusted.** Phase 1 only needs a handful of settings; SQLite arrives with history and the trusted-device list | — |
| Installer | NSIS via Tauri bundler | **Adopt.** Per-user install, no admin needed. A portable build ships alongside | WiX/MSI (for enterprise later) |
| CI/CD | GitHub Actions | **Adopt.** Tests on every push; tagged releases build the installer and checksums | — |

## Top technical risks

1. **Latency.** Capture → encode → network → decode must stay under ~80 ms on a LAN.
   We'll measure in Phase 3 before building more on top.
2. **Secure desktop / UAC prompts.** A normal user process cannot see or control the
   UAC secure desktop or the lock screen. Unattended access across logon needs a Windows
   service that launches a helper into the active session (the approach RustDesk and
   others use). This is complex and security-critical; scheduled for Phase 5 with extra
   review.
3. **webrtc-rs maturity**, mitigated by the transport abstraction.
4. **Relay bandwidth cost.** A 1080p session uses roughly 2–8 Mbit/s. Relayed sessions
   (about 10–20% of connections, by industry estimates) cost real money at scale. Self-hosting
   docs give cost estimates.
5. **Code signing.** Unsigned installers trigger SmartScreen warnings. A 1.0 release needs
   an OV/EV certificate or Azure Trusted Signing.
6. **Abuse by scammers.** Mitigated by UX (see the threat model), not by technology alone.

## Learning from existing projects

RustDesk (AGPL-3.0) is the closest prior art. We study its architecture (service/helper
split, rendezvous plus relay) but **do not copy code** unless we accept AGPL obligations,
which our licence choice allows. Sunshine/Moonlight inform the low-latency capture and
encode pipeline.

## Licensing

**Recommendation: GNU AGPL-3.0-only.**

- Anyone can use, modify and redistribute the app for free.
- Anyone who distributes a modified version, **or runs a modified signaling server as a
  network service**, must publish their source. This prevents a closed, rebranded fork of
  the app or server, which matters for a tool scammers would love to repackage.
- It is compatible with RustDesk's AGPL code, should we ever reuse some.
- Trade-off: some companies avoid AGPL. A permissive licence (MIT/Apache-2.0) would
  maximise adoption but allows closed forks. If you prefer that, decide before outside
  contributions arrive, because relicensing later needs every contributor's consent.

**Dependency licences.** Tauri, React, axum, tokio, serde, webrtc-rs and RustCrypto are
MIT/Apache-2.0 and compatible with AGPL. coturn (BSD) runs as a separate container.
openh264 is BSD-licensed source, but the patent licence applies only to Cisco's binaries.
CI will run `cargo deny` to catch incompatible licences (Phase 7).
