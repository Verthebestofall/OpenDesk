# Plan

One phase at a time. Each phase ends with: build passes, tests run and pass, docs and
[PROGRESS.md](PROGRESS.md) updated, and a descriptive commit.

| Phase | Scope | Exit criteria |
| --- | --- | --- |
| **1** ✅ | Architecture, tech evaluation, threat model, repo scaffolding, CI | Workspace builds; core and signaling tests pass; app launches |
| **2** ✅ | Desktop UI polish, local screen capture (DXGI), multi-monitor enumeration, local preview | App shows a live preview of the local screen at 30+ fps with low CPU |
| **3** ✅ | LAN streaming (H.264 over WebRTC), authorized remote mouse/keyboard, view-only mode, full-screen, session indicator, disconnect | Two PCs on one LAN: view and control with host approval; latency measured |
| **4** ◐ | Internet connectivity: signaling client, STUN/TURN, device key pairs, fingerprint verification, `wss://` | Two PCs on different networks connect without port forwarding |
| **5** ◐ | Device pairing and trusted devices, PIN-based unattended access, Windows service/helper, start with Windows, SQLite, connection history | Unattended access works across reboot and lock screen; revocation works |
| **6** ◐ | Hardware encoding, bandwidth adaptation, quality/FPS controls, clipboard sync, auto-reconnect | Measured improvements vs Phase 3 baseline |
| **7** ◐ | Security review, fuzzing of protocol parsing, `cargo deny`/audit, bug fixing | No open high-severity issues |
| 8 | Installer and portable builds, code signing, docs, release | v1.0.0 released (with approval) |

✅ done · ◐ partly done (what's missing is in [TASKS.md](TASKS.md))

Releases and public infrastructure deployments happen only with the maintainer's approval.
