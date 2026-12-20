# Progress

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
