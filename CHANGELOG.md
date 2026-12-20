# Changelog

All notable changes are recorded here. Format: [Keep a Changelog](https://keepachangelog.com/).

## [Unreleased]

## [0.2.0] - 2026-12-20

### Added
- Remote viewing and control: screen capture (DXGI on Windows), low-latency H.264 over
  WebRTC, mouse, keyboard and wheel, view-only mode, full screen, multi-monitor, quality
  presets and live stats.
- A connection server built into the app, so computers on one network need nothing else.
- Security code shown on both sides to detect interception.
- Clipboard sync, automatic bitrate adaptation, short reconnect after network blips.
- Unattended access to your own computers: trusted devices, saved computers, PIN with
  lockout. Connection history. Optional start at sign-in.
- Property tests for all network parsers; dependency audit in CI.

## [0.1.0] - 2026-12-20

### Added
- Auto-update: the app checks the newest GitHub release at start-up, verifies the
  signed installer and installs it, with a visible banner and a Settings toggle.
- Release workflow publishes a single `OpenDesk-Setup.exe` plus the updater's
  `latest.json` and signature.
- Phase 1: architecture, threat model, technology evaluation.
- `opendesk-core`: support codes, Argon2id PIN hashing, brute-force limiter, device ids,
  signaling protocol v1.
- Self-hostable signaling server with rate limiting, expiry and integration tests.
- Desktop app shell (Tauri + React): navigation, themes, device naming, support codes,
  PIN management, unattended-access consent.
- Docker Compose deployment (signaling, coturn, Caddy).
- CI, release and GitHub Pages workflows.
