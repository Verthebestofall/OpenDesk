# Progress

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
