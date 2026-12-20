import { createContext, useContext, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, HostEvent } from "./api";

export interface HostState {
  phase: "idle" | "waiting" | "request" | "live";
  lanIp: string | null;
  builtin: boolean;
  viewerName: string | null;
  viewOnly: boolean;
  verification: string | null;
  unattended: boolean;
  trusted: boolean;
  stats: Extract<HostEvent, { kind: "stats" }> | null;
  lastReason: string | null;
}

const initial: HostState = {
  phase: "idle",
  lanIp: null,
  builtin: false,
  viewerName: null,
  viewOnly: false,
  verification: null,
  unattended: false,
  trusted: false,
  stats: null,
  lastReason: null,
};

const Ctx = createContext<HostState>(initial);
export const useHost = () => useContext(Ctx);

export function HostProvider({ children }: { children: React.ReactNode }) {
  const [s, set] = useState<HostState>(initial);
  useEffect(() => {
    const un = listen<HostEvent>("host", ({ payload: e }) => {
      set((p) => {
        switch (e.kind) {
          case "waiting":
            return { ...initial, phase: "waiting", lanIp: e.lanIp, builtin: e.builtin };
          case "request":
            return { ...p, phase: "request" };
          case "connected":
            return {
              ...p,
              phase: "live",
              viewerName: e.viewerName,
              viewOnly: e.viewOnly,
              verification: e.verification,
              unattended: e.unattended,
              trusted: e.trusted,
            };
          case "stats":
            return { ...p, stats: e };
          case "ended":
            return { ...initial, lastReason: e.reason };
        }
      });
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  // Reflect sharing in the window title so it shows in the taskbar too.
  useEffect(() => {
    document.title = s.phase === "live" ? "● Sharing your screen · OpenDesk" : "OpenDesk Remote";
  }, [s.phase]);

  return <Ctx.Provider value={s}>{children}</Ctx.Provider>;
}

/** The approval prompt and the always-visible "being viewed" bar. */
export function HostOverlay() {
  const s = useHost();
  const [allowControl, setAllowControl] = useState(true);
  const [viewOnly, setViewOnly] = useState(false);
  const [trusted, setTrusted] = useState(false);
  const [trustMsg, setTrustMsg] = useState<string | null>(null);
  useEffect(() => setViewOnly(s.viewOnly), [s.viewOnly, s.phase]);
  useEffect(() => {
    setTrusted(s.trusted);
    setTrustMsg(null);
  }, [s.trusted, s.phase]);

  if (s.phase === "request") {
    return (
      <div className="modal-backdrop">
        <div className="modal">
          <h2>Someone wants to connect</h2>
          <p>
            A person entered your support code. Only allow this if you gave the code to them
            yourself and you trust them. They will see everything on your screen.
          </p>
          <label className="row">
            <input type="checkbox" checked={allowControl} onChange={(e) => setAllowControl(e.target.checked)} />
            Let them control my mouse and keyboard
          </label>
          <div className="row">
            <button className="primary" onClick={() => api.hostDecide(true, allowControl)}>
              Allow
            </button>
            <button className="danger" onClick={() => api.hostDecide(false, false)}>
              Decline
            </button>
          </div>
        </div>
      </div>
    );
  }
  if (s.phase === "live") {
    return (
      <div className="sharing-bar">
        <span>
          ● <strong>{s.viewerName}</strong> {viewOnly ? "is viewing" : "is viewing and controlling"} your
          screen
          {s.unattended && <span className="small"> · unattended (trusted device + PIN)</span>}
          {s.stats && (
            <span className="small">
              {" "}
              · {s.stats.fps.toFixed(0)} fps · {s.stats.rttMs?.toFixed(0) ?? "?"} ms
            </span>
          )}
          {s.verification && (
            <span className="small" title="Both screens should show the same security code. If they differ, disconnect.">
              {" "}
              · security code <span className="mono">{s.verification}</span>
            </span>
          )}
        </span>
        <span className="row">
          <label className="row small">
            <input
              type="checkbox"
              checked={viewOnly}
              onChange={(e) => {
                setViewOnly(e.target.checked);
                api.hostSetViewOnly(e.target.checked);
              }}
            />
            View only
          </label>
          {!trusted && (
            <button
              title="Lets this device connect later without you clicking Allow, if it also knows your unattended PIN"
              onClick={() =>
                api
                  .hostTrustViewer()
                  .then(() => {
                    setTrusted(true);
                    setTrustMsg("Trusted");
                  })
                  .catch((e) => setTrustMsg(String(e)))
              }
            >
              Trust this device
            </button>
          )}
          {trustMsg && <span className="small">{trustMsg}</span>}
          <button className="danger" onClick={() => api.hostStop()}>
            Disconnect
          </button>
        </span>
      </div>
    );
  }
  return null;
}
