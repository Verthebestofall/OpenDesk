# Threat Model

Remote desktop software is a high-value target. It is also abused by tech-support
scammers. This document lists who we defend against and how. It will be revised before
1.0 and handed to an independent reviewer.

## Assets

1. Control of, and visibility into, the host computer.
2. The host's PIN and device private key.
3. Session contents (screen, keystrokes, clipboard).
4. Metadata: who connects to whom, and when.

## Adversaries

| Adversary | Capability |
| --- | --- |
| A. Remote guesser | Can reach the signaling server and try codes or PINs |
| B. Network attacker | Can observe or modify traffic between peers and servers |
| C. Malicious signaling/TURN operator | Controls the server the user configured |
| D. Social engineer (scammer) | Persuades a user to share a code or approve a session |
| E. Local malware | Runs on the host as the same user |

## Mitigations

| Threat | Mitigation | Status |
| --- | --- | --- |
| A guesses a support code | 12 digits (10¹² space), 5-min TTL, single use, per-IP exponential lockout, **and the host must approve every connection** | Done, tested |
| A guesses an unattended PIN | PIN needs a trusted device key as well; host-side attempt limiter; Argon2id hash; trivial PINs rejected | Hash and limiter done; enforcement Phase 5 |
| B reads or alters a session | WebRTC DTLS-SRTP end-to-end; signaling over TLS (`wss://`) | Phase 3–4 |
| C impersonates a peer (MITM) | DTLS fingerprints bound to long-term device keys and shown for verification; the server only forwards opaque blobs | Phase 4 |
| C logs metadata | Self-hostable server; logs no codes or payloads by default; documented | Partly done |
| C or A floods the server | 64 KiB message cap, one client per session, expiry sweep; reverse-proxy connection limits documented | Partly done |
| D talks a user into approving | Approval dialog names what is being granted; permanent on-screen indicator; one-click disconnect; no silent or hidden mode, ever | Phase 3 |
| E reads the PIN | Only a hash is stored; private keys in DPAPI-protected Credential Manager. Same-user malware is out of scope: it can already control the desktop | By design |
| Unauthorized background access | Unattended mode off by default, needs PIN + consent; no service runs unless enabled | Done (setting); Phase 5 (service) |
| Replay of signaling messages | Codes are single-use; DTLS handshakes are fresh per session; Phase 4 adds signed, nonce-bearing join requests for unattended mode | Phase 4–5 |

## Non-goals

- Hiding the app from the user, AV/EDR bypass, or covert operation. These will never be
  added, and pull requests that add them will be refused.
- Protection against an attacker who already has admin rights on the host.

## Crypto policy

No custom cryptography. We use RustCrypto `argon2`, `ring`/`rustls` via webrtc-rs, and the
OS CSPRNG. Any change touching crypto needs two maintainer reviews.
