# Architecture

## Components

```
┌────────────────────────── OpenDesk desktop app (Tauri) ──────────────────────────┐
│  React UI (WebView2)  ◄── IPC commands ──►  Rust backend                          │
│                                              ├─ settings store (JSON, app dir)    │
│                                              ├─ opendesk-core (codes, PIN, limits)│
│                                              ├─ capture   (DXGI Desktop Dup.)  P2 │
│                                              ├─ encoder   (Media Foundation H.264,│
│                                              │             openh264 fallback)  P6 │
│                                              ├─ input     (SendInput)          P3 │
│                                              └─ transport (webrtc-rs)        P3-4 │
└───────────────────────────────────────────────────────────────────────────────────┘
          │  WebSocket (wss)                        ▲ DTLS-SRTP media + SCTP data
          ▼                                         │ channels, peer-to-peer
┌─────────────────────┐                   ┌─────────┴─────────┐
│ opendesk-signaling   │                   │ coturn (STUN/TURN) │  only if P2P fails
│ introduces peers     │                   └───────────────────┘
└─────────────────────┘
```

`P2`…`P6` mark the phase in which a part lands (see [PLAN.md](PLAN.md)). Unmarked parts exist.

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

Peer identity: each device has a long-term key pair (Phase 4). Its DTLS certificate
fingerprint is bound to the device identity and shown to users for verification, so a
malicious signaling server cannot man-in-the-middle a session undetected.

## Remote Access (own devices, unattended)

Planned for Phase 5. A device pairs with another once, exchanging public keys (trusted
device list). Unattended connections require **both** a trusted device key **and** the
host's PIN, which is verified against an Argon2id hash on the host. Unattended access is
off by default and needs a PIN and an explicit consent dialog to turn on.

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

`%APPDATA%\com.opendesk.remote\settings.json`, written atomically. It holds the device ID,
the name, the Argon2id PIN hash, preferences and the signaling URL. SQLite will be
introduced in Phase 5, when connection history and the trusted-device list need queries.
Private keys go in Windows Credential Manager (DPAPI), not in this file.

## Cross-platform plan

Platform-specific code (capture, input, encoding) sits behind traits in the desktop
backend, so Linux (PipeWire, uinput, VA-API) and macOS (ScreenCaptureKit, CGEvent,
VideoToolbox) can be added later without touching the protocol or UI.
