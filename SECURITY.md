# Security Policy

OpenDesk Remote is **pre-release software**. Don't use it to protect anything important
until v1.0 has passed an independent security review.

## Reporting a vulnerability

Please **don't open a public issue.** Use GitHub's private
[security advisory](../../security/advisories/new) form. Include steps to reproduce, the
affected version, and the impact. We aim to reply within 7 days and to ship a fix within
90 days, coordinating disclosure with you.

## Scope

In scope: the desktop app, the signaling server, the protocol, and the Docker deployment.
See [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md) for what we defend against.

## Commitments

- No custom cryptography, no telemetry, no hidden operation mode.
- Signed releases with published SHA-256 checksums (code signing from v1.0).
