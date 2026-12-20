# OpenDesk Remote

A free, open-source, standalone remote desktop app for Windows, in the spirit of the
original Chrome Remote Desktop: install it, generate a code, done. No browser, no
extension, no account, no telemetry.

> [!WARNING]
> **Pre-release.** Viewing and controlling another computer works, on a local network
> out of the box and over the internet with your own server. It has not had an
> independent security review yet. See [PROGRESS.md](PROGRESS.md) for exactly what works,
> with measured numbers, and [PLAN.md](PLAN.md) for the road to 1.0.

## Features

| Remote Access (your own computers) | Remote Support (helping someone) |
| --- | --- |
| Name and register your computers | Generate a 12-digit, 5-minute, single-use code |
| PIN + trusted-device authorization | The other person enters it |
| Optional unattended access (explicit opt-in) | You approve or deny every request |
| Start with Windows (opt-in) | Disconnect any time, no account needed |

Sessions show a security code on both screens, a red bar on the shared computer, and
sync the clipboard. On one network nothing else is needed: the app has its own
connection server built in.

One app is both host and client. Connections are peer-to-peer and end-to-end encrypted
(WebRTC / DTLS-SRTP), falling back to an encrypted TURN relay only when a direct path
can't be found. No router port forwarding needed.

## Download

Grab **`OpenDesk-Setup.exe`** from the [latest release](../../releases/latest). That one
file is all you need: it installs OpenDesk for your user account (no admin prompt), and
from then on the app keeps itself on the newest version. Each time it starts it checks
the latest GitHub release, verifies the new installer's signature, installs it and
restarts. You can turn automatic installs off in **Settings > Updates**.

The release also carries `latest.json` and `OpenDesk-Setup.exe.sig` (read by the
updater) and `SHA256SUMS.txt`. Verify a download in PowerShell:

```powershell
Get-FileHash .\OpenDesk-Setup.exe -Algorithm SHA256
```

Publishing a new version is described in [docs/RELEASING.md](docs/RELEASING.md).

## Build from source

Requirements: Windows 10/11, [Rust](https://rustup.rs) (stable), Node.js 20+, and the
Visual Studio 2022 Build Tools (C++ workload). WebView2 ships with Windows 11.

```powershell
git clone https://github.com/Verthebestofall/OpenDesk
cd OpenDesk\apps\desktop
npm install
npm run tauri dev      # run the app
npm run tauri build    # build the installer into target\release\bundle\nsis
```

Run the tests from the repo root:

```powershell
cargo test --workspace
```

## Self-hosting

On one local network nothing is needed: enter the other computer's code and address.
Internet connections need a small signaling server (and optionally a TURN relay). Both
run from one `docker compose up`. See [docs/SELF_HOSTING.md](docs/SELF_HOSTING.md).

## Repository layout

```
apps/desktop/          Tauri + React desktop app (host and client)
crates/opendesk-core/  Shared logic: codes, PIN hashing, rate limiting, protocol, video framing
crates/opendesk-media/ Screen capture and H.264 encode/decode
crates/opendesk-session/ WebRTC sessions: host, viewer, input, signaling client
server/signaling/      Self-hostable signaling server (Rust, axum, WebSocket)
deploy/                Docker Compose for signaling + TURN + TLS
docs/                  Architecture, threat model, self-hosting, tech evaluation
site/                  GitHub Pages website
```

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md): how the pieces fit
- [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md): what we defend against and how
- [docs/TECH_EVALUATION.md](docs/TECH_EVALUATION.md): stack choices, risks, licensing
- [docs/RELEASING.md](docs/RELEASING.md): publishing a release and how auto-update works
- [SECURITY.md](SECURITY.md): reporting vulnerabilities
- [CONTRIBUTING.md](CONTRIBUTING.md)

## License

[GNU AGPL v3](LICENSE). See [docs/TECH_EVALUATION.md](docs/TECH_EVALUATION.md#licensing)
for why, and what it means for forks and self-hosted servers.
