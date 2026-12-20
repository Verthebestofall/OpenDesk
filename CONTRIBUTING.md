# Contributing

Thanks for helping! Before you start:

1. Read [PLAN.md](PLAN.md) and [TASKS.md](TASKS.md). Work follows the current phase.
2. For anything large, open an issue first.
3. `cargo test --workspace` and `npm run build` (in `apps/desktop`) must pass.
4. Run `cargo fmt` and `cargo clippy --workspace -- -D warnings`.
5. Changes that touch authentication, crypto, the protocol or input injection need two
   maintainer approvals, plus an update to [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md)
   if the threat picture changes.
6. Never add features that hide the app, bypass security software, or operate covertly.

By contributing, you agree your work is licensed under the AGPL-3.0.
