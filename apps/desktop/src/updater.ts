import { check, Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

/**
 * Update flow, backed by the Tauri updater plugin. The app reads latest.json from the
 * newest GitHub release, verifies the installer's signature against the public key in
 * tauri.conf.json, and only then installs it.
 */
export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "none" }
  | { kind: "available"; version: string; notes?: string }
  | { kind: "downloading"; version: string; percent: number | null }
  | { kind: "installing"; version: string }
  | { kind: "error"; message: string };

let pending: Update | null = null;

/** Looks for a newer release. Returns its version, or null if this is the newest. */
export async function checkForUpdate(): Promise<{ version: string; notes?: string } | null> {
  pending = await check();
  return pending ? { version: pending.version, notes: pending.body } : null;
}

/** Downloads, verifies and installs the update found by checkForUpdate, then restarts. */
export async function installUpdate(onProgress: (percent: number | null) => void) {
  if (!pending) throw new Error("no update to install");
  let total = 0;
  let done = 0;
  await pending.downloadAndInstall((ev) => {
    if (ev.event === "Started") {
      total = ev.data.contentLength ?? 0;
      onProgress(total ? 0 : null);
    } else if (ev.event === "Progress") {
      done += ev.data.chunkLength;
      onProgress(total ? Math.min(100, Math.round((done / total) * 100)) : null);
    }
  });
  // On Windows the installer closes the app itself and starts it again when done.
  await relaunch();
}
