# Changelog

All notable changes are recorded here. Format: [Keep a Changelog](https://keepachangelog.com/).

## [Unreleased]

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
