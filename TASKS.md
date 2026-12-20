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
- [ ] Maintainer: add `TAURI_SIGNING_PRIVATE_KEY` secret, make the repo public, tag v0.1.0
- [ ] Authenticode code signing so SmartScreen stops warning (Phase 8)

## Phase 2 — next
- [ ] `capture` module: DXGI Desktop Duplication behind a `Capturer` trait
- [ ] Monitor enumeration plus a monitor picker in the UI
- [ ] Local preview window, with FPS/CPU overlay for measurement
- [ ] Unit tests for frame conversion; manual test checklist for capture

## Later
- [ ] Move PIN verification attempts behind the host-side limiter (Phase 5)
- [ ] Trust `X-Forwarded-For` only from a configured proxy (signaling)
- [ ] Per-IP connection cap in the signaling server
- [ ] `cargo deny` in CI
- [ ] Desktop app icon and branding
