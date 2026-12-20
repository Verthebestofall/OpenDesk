# CLAUDE.md

Context for AI-assisted development sessions on OpenDesk Remote.

## Start here
Read PLAN.md (phases), PROGRESS.md (state), TASKS.md (next steps), ARCHITECTURE.md and
docs/THREAT_MODEL.md before changing anything.

## Rules
- One phase at a time. Update PROGRESS.md and TASKS.md at the end of each work session.
- No fake or simulated features. A feature that isn't built is marked with `<NotYet>` in
  the UI, never a button that pretends to work.
- Never claim tests pass without running them: `cargo test --workspace` and
  `npm run build` in apps/desktop.
- No custom crypto. No hidden or covert operation. No telemetry.
- Ask the maintainer before releases, deploying infrastructure, or destructive operations.

## Layout
- `crates/opendesk-core`: pure logic, no I/O. Put anything testable here.
- `server/signaling`: axum WebSocket server. `src/lib.rs` holds all of the logic.
- `apps/desktop`: Tauri 2. Rust in `src-tauri/src`, React in `src/`.
  Tauri commands are listed in `src-tauri/src/lib.rs` and wrapped in `src/api.ts`.

## Commands
```
cargo test --workspace
cd apps/desktop && npm install && npm run tauri dev
cargo run -p opendesk-signaling          # listens on 0.0.0.0:8080
```
