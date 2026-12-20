# Architecture

## Components

```
┌──────────────────────────── OpenDesk desktop app (Tauri 2) ─────────────────────────────┐
│ React UI (WebView2)                     Rust backend (apps/desktop/src-tauri)           │
│  ├─ viewer: WebCodecs H.264 → canvas ◄── raw IPC channel ── remote.rs (host & viewer)   │
│  └─ pages, approval dialog, red bar      ├─ settings.json, history.json, identity.pem   │
│                                          ├─ built-in signaling server (port 47800)      │
│                                          ├─ opendesk-session: WebRTC, host, viewer,     │
│                                          │   input (enigo), auth, signaling client      │
│                                          ├─ opendesk-media: capture (DXGI / X11 /       │
│                                          │   xcap), H.264 (OpenH264)                    │
│                                          └─ opendesk-core: codes, PIN, limiter,         │
│                                              control messages, video framing            │
└──────────────────────────────────────────────────────────────────────────────────────────┘
          │  WebSocket (ws on a LAN, wss online)      ▲ DTLS + SCTP data channels,
          ▼                                           │ peer-to-peer
┌──────────────────────────────┐            ┌─────────┴─────────┐
│ opendesk-signaling           │            │ coturn (STUN/TURN) │  only if P2P fails
│ (in the app, or self-hosted) │            └───────────────────┘
└──────────────────────────────┘
```

## Latency path

capture thread (DXGI frame-changed wait) → one-slot "newest frame" mailbox → encode
thread (OpenH264, skips while the video channel has > 256 KiB queued) → 16 KiB chunks on
an unordered, no-retransmit data channel → reassembler (drops late or incomplete frames
and asks for a keyframe once) → raw IPC → WebCodecs `optimizeForLatency` → canvas.
Nothing in the path waits for an old frame. Control messages and input use a separate
reliable, ordered channel. Bitrate backs off 25% when the channel backs up and recovers
10% per second.

Hardware encoding (Media Foundation) is planned for Phase 6; see [PLAN.md](PLAN.md).

## Connection flow (Remote Support)

1. Host clicks *Generate support code*: 12 random digits from the OS CSPRNG, valid 5 min.
2. Host opens a WebSocket to the signaling server and sends `host {code}`.
3. Client enters the code and sends `join {code}`. Failed joins are rate-limited per IP
   with exponential lockout.
4. Server sends `join_request` to the host. **The host must click Approve.**
5. On approval both peers get `paired`, then exchange SDP offer/answer and ICE candidates
   as opaque `signal` payloads. The server never interprets or stores them.
6. WebRTC connects directly (ICE/STUN) or via TURN. Video and input flow over the
   DTLS-encrypted connection. The signaling server is no longer involved.
7. When either side leaves, the session and its code are destroyed (single use).

Peer identity: each device keeps a long-term certificate (`identity.pem`, ECDSA P-256,
made by webrtc-rs). Both sides show a 6-digit security code derived from the two DTLS
fingerprints in the SDP, so a signaling server that swapped in its own keys would show
different codes on the two screens.

## Remote Access (own devices, unattended)

1. Connect once with a support code. On the host, choose **Trust this device** in the
   red bar: the viewer's certificate fingerprint goes into `trustedDevices`. On the
   viewer, choose **Save this computer**: the host's fingerprint and access code go into
   `savedComputers`.
2. With unattended access on (PIN + consent dialog), the host registers a stable
   12-digit access code (derived from its device id) with the signaling server and
   renews it every 4 minutes.
3. A connection to that code is approved at the server automatically, but nothing is
   shared yet. The viewer first checks that the host presents the saved fingerprint
   (otherwise it stops and never sends the PIN), then sends the PIN over the encrypted
   control channel.
4. The host accepts only if the viewer's fingerprint is trusted **and** the PIN matches
   the Argon2id hash. Failures are limited per device and globally. On success the
   window comes forward and the red bar shows, as for any session.

This runs inside the app, so it works while the user is signed in. Reaching the
sign-in screen, lock screen and UAC prompts needs a Windows service (not built yet).

## Signaling protocol

JSON over WebSocket, defined in `crates/opendesk-core/src/protocol.rs`. Version 1.
Messages are at most 64 KiB.

| Client → server | Server → client |
| --- | --- |
| `host {version, code}` | `hosting {expires_in_secs}` |
| `join {version, code}` | `join_request`, `awaiting_approval` |
| `decision {approved}` | `paired`, `rejected` |
| `signal {payload}` | `signal {payload}` |
| `leave` | `peer_left`, `error {code, message}` |

## Local storage

In the app config directory (`%APPDATA%\com.opendesk.remote\` on Windows), all written
atomically:
- `settings.json`: device id and name, Argon2id PIN hash, preferences, signaling URL,
  STUN/TURN servers, trusted devices and saved computers.
- `history.json`: the last 200 connections. Never sent anywhere.
- `identity.pem`: the device certificate and private key (owner-only permissions on
  Linux/macOS; the per-user profile on Windows). Moving it to DPAPI is planned.

## Cross-platform plan

Platform-specific code (capture, input, encoding) sits behind traits in the desktop
backend, so Linux (PipeWire, uinput, VA-API) and macOS (ScreenCaptureKit, CGEvent,
VideoToolbox) can be added later without touching the protocol or UI.
