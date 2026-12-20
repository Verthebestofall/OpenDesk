import { useEffect, useRef } from "react";
import { checkForUpdate, installUpdate, UpdateState } from "../updater";

/**
 * Checks for a new release when the app starts. With automatic updates on, a found update
 * downloads and installs straight away; otherwise the banner offers an "Update now" button.
 * Every step is shown on screen.
 */
export function UpdateBanner({
  auto,
  state,
  setState,
}: {
  auto: boolean;
  state: UpdateState;
  setState: (s: UpdateState) => void;
}) {
  const started = useRef(false);

  useEffect(() => {
    if (started.current || import.meta.env.DEV) return;
    started.current = true;
    runCheck(auto, setState);
  }, [auto, setState]);

  switch (state.kind) {
    case "available":
      return (
        <div className="update-banner">
          <span>OpenDesk {state.version} is available.</span>
          <button onClick={() => runInstall(state.version, setState)}>Update now</button>
        </div>
      );
    case "downloading":
      return (
        <div className="update-banner">
          Downloading OpenDesk {state.version}
          {state.percent !== null ? ` · ${state.percent}%` : "…"}
        </div>
      );
    case "installing":
      return (
        <div className="update-banner">
          Installing OpenDesk {state.version}. The app will restart in a moment.
        </div>
      );
    case "error":
      return (
        <div className="update-banner err">
          <span>Update failed: {state.message}</span>
          <button onClick={() => runCheck(true, setState)}>Try again</button>
        </div>
      );
    default:
      return null;
  }
}

export async function runCheck(autoInstall: boolean, setState: (s: UpdateState) => void) {
  setState({ kind: "checking" });
  try {
    const found = await checkForUpdate();
    if (!found) return setState({ kind: "none" });
    if (autoInstall) return runInstall(found.version, setState);
    setState({ kind: "available", ...found });
  } catch (e) {
    setState({ kind: "error", message: String(e) });
  }
}

async function runInstall(version: string, setState: (s: UpdateState) => void) {
  try {
    setState({ kind: "downloading", version, percent: null });
    await installUpdate((percent) =>
      setState(
        percent === 100 ? { kind: "installing", version } : { kind: "downloading", version, percent },
      ),
    );
  } catch (e) {
    setState({ kind: "error", message: String(e) });
  }
}
