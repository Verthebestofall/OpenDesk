# Self-Hosting

Internet connections need two small services you can run yourself:

- **Signaling server**: introduces two computers. It uses little CPU and almost no
  bandwidth (a few KB per session).
- **TURN relay** (coturn): forwards encrypted traffic only when a direct peer-to-peer path
  is impossible (strict NATs, some corporate networks). This is where bandwidth costs come
  from.

LAN-only use needs neither.

## Requirements

- A Linux VPS with a public IP and Docker installed. 1 vCPU / 1 GB RAM is plenty for
  signaling.
- A domain name pointing at it (for automatic HTTPS).
- Open ports: TCP 80 and 443; TCP and UDP 3478; UDP 49160–49200.

## Deploy

```bash
git clone https://github.com/Verthebestofall/OpenDesk
cd OpenDesk/deploy
cp .env.example .env      # set OPENDESK_DOMAIN and TURN_SECRET
docker compose up -d
curl https://YOUR_DOMAIN/healthz   # → ok
```

Then in the app go to **Settings → Signaling server** and enter `wss://YOUR_DOMAIN/ws`.

## Signaling server only (no Docker)

```bash
cargo run --release -p opendesk-signaling
# OPENDESK_BIND=0.0.0.0:8080 by default; put a TLS reverse proxy in front of it
```

## Costs (rough, December 2026)

| Item | Estimate |
| --- | --- |
| VPS for signaling + TURN | $5–10 per month |
| Relayed session bandwidth | 1–4 GB per relayed hour at 1080p |
| Example: 100 relayed hours per month | ~100–400 GB; usually inside a VPS's included transfer |

Most sessions connect directly and use no relay bandwidth at all.

## Privacy

The signaling server logs connection events at `info` level, but never support codes or
signaling payloads. TURN only sees encrypted traffic. Set `RUST_LOG=warn` to log less.

## Behind another proxy

Rate limiting uses the TCP peer address. Behind a load balancer every client shares that
address. Trusting `X-Forwarded-For` from a configured proxy is on the task list; until
then, keep Caddy as the only proxy in front of the server.
