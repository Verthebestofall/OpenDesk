import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, DeviceInfo, InputEvent, MonitorInfo, MouseButton, ViewerEvent } from "../api";
import { ConnectionMeta } from "./ConnectCard";
import { StreamDecoder } from "../video";

type Stats = Extract<ViewerEvent, { kind: "stats" }>;

const BUTTONS: MouseButton[] = ["left", "middle", "right", "back", "forward"];

const QUALITY = {
  fast: { label: "Fastest", kbps: 4000, fps: 60 },
  balanced: { label: "Balanced", kbps: 8000, fps: 60 },
  sharp: { label: "Sharpest", kbps: 20000, fps: 60 },
  saver: { label: "Data saver", kbps: 1500, fps: 30 },
} as const;

export interface ViewerSession {
  hostName: string;
  monitors: MonitorInfo[];
  activeMonitor: number;
  viewOnly: boolean;
  accessCode: string | null;
}

/** Full-window remote screen with input capture. */
export function Viewer({
  register,
  onEnd,
  meta,
  device,
  setDevice,
}: {
  /** Gives the parent the function that feeds frames and events in. */
  register: (sink: { frame: (b: ArrayBuffer) => void; event: (e: ViewerEvent) => void }) => void;
  onEnd: (reason: string) => void;
  meta: ConnectionMeta;
  device: DeviceInfo;
  setDevice: (d: DeviceInfo) => void;
}) {
  const [hostFingerprint, setHostFingerprint] = useState<string | null>(null);
  const [saveMsg, setSaveMsg] = useState<string | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const decoder = useRef<StreamDecoder | null>(null);
  const [info, setInfo] = useState<ViewerSession | null>(null);
  const [stats, setStats] = useState<Stats | null>(null);
  const [verification, setVerification] = useState<string | null>(null);
  const [showStats, setShowStats] = useState(true);
  const [fullscreen, setFullscreen] = useState(false);
  const [quality, setQuality] = useState<keyof typeof QUALITY>("balanced");
  const viewOnly = info?.viewOnly ?? true;
  const viewOnlyRef = useRef(viewOnly);
  viewOnlyRef.current = viewOnly;

  useEffect(() => {
    if (!canvas.current) return;
    const d = new StreamDecoder(canvas.current, () => api.viewerRequestKeyframe().catch(() => {}));
    decoder.current = d;
    register({
      frame: (b) => d.push(b),
      event: (e) => {
        if (e.kind === "hostInfo") setInfo(e);
        else if (e.kind === "stats") setStats(e);
        else if (e.kind === "connected") {
          setVerification(e.verification);
          setHostFingerprint(e.hostFingerprint);
        }
        else if (e.kind === "ended") onEnd(e.reason);
      },
    });
    return () => d.close();
  }, []);

  // Input capture.
  useEffect(() => {
    const el = canvas.current!;
    let lastMove = 0;
    let pendingMove: InputEvent | null = null;
    const send = (ev: InputEvent) => {
      if (!viewOnlyRef.current) api.viewerInput(ev).catch(() => {});
    };
    const pos = (e: MouseEvent | PointerEvent) => {
      // The canvas is letterboxed with object-fit: contain; map into the picture.
      const r = el.getBoundingClientRect();
      const scale = Math.min(r.width / el.width, r.height / el.height);
      const w = el.width * scale;
      const h = el.height * scale;
      const x = (e.clientX - r.left - (r.width - w) / 2) / w;
      const y = (e.clientY - r.top - (r.height - h) / 2) / h;
      return { x: Math.min(1, Math.max(0, x)), y: Math.min(1, Math.max(0, y)) };
    };
    const onMove = (e: PointerEvent) => {
      const ev: InputEvent = { kind: "mouse_move", ...pos(e) };
      const now = performance.now();
      // Coalesce to at most one move every 4 ms (250 Hz) without delaying the latest one.
      if (now - lastMove >= 4) {
        lastMove = now;
        pendingMove = null;
        send(ev);
      } else {
        if (!pendingMove) setTimeout(() => pendingMove && (send(pendingMove), (pendingMove = null), (lastMove = performance.now())), 4);
        pendingMove = ev;
      }
    };
    const onDown = (e: PointerEvent) => {
      el.focus();
      send({ kind: "mouse_move", ...pos(e) });
      send({ kind: "mouse_button", button: BUTTONS[e.button] ?? "left", down: true });
      e.preventDefault();
    };
    const onUp = (e: PointerEvent) => {
      send({ kind: "mouse_button", button: BUTTONS[e.button] ?? "left", down: false });
      e.preventDefault();
    };
    const onWheel = (e: WheelEvent) => {
      const unit = e.deltaMode === 1 ? 1 : e.deltaMode === 2 ? 3 : 1 / 100;
      send({ kind: "wheel", dx: e.deltaX * unit, dy: e.deltaY * unit });
      e.preventDefault();
    };
    const onKey = (down: boolean) => (e: KeyboardEvent) => {
      if (document.activeElement !== el) return;
      // Ctrl+Alt+Shift+F leaves full screen locally instead of going to the host.
      if (down && e.ctrlKey && e.altKey && e.shiftKey && e.code === "KeyF") return;
      if (e.code) send({ kind: "key", code: e.code, down });
      e.preventDefault();
    };
    const keydown = onKey(true);
    const keyup = onKey(false);
    const blur = () => send({ kind: "release_all" });
    const ctx = (e: Event) => e.preventDefault();
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("contextmenu", ctx);
    el.addEventListener("blur", blur);
    window.addEventListener("keydown", keydown);
    window.addEventListener("keyup", keyup);
    window.addEventListener("blur", blur);
    el.focus();
    return () => {
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointerup", onUp);
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("contextmenu", ctx);
      el.removeEventListener("blur", blur);
      window.removeEventListener("keydown", keydown);
      window.removeEventListener("keyup", keyup);
      window.removeEventListener("blur", blur);
    };
  }, []);

  async function toggleFullscreen() {
    const next = !fullscreen;
    await getCurrentWindow().setFullscreen(next).catch(() => {});
    setFullscreen(next);
    canvas.current?.focus();
  }

  useEffect(() => {
    const exit = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.altKey && e.shiftKey && e.code === "KeyF") toggleFullscreen();
    };
    window.addEventListener("keydown", exit);
    return () => window.removeEventListener("keydown", exit);
  });

  async function disconnect() {
    await api.viewerDisconnect().catch(() => {});
    if (fullscreen) await getCurrentWindow().setFullscreen(false).catch(() => {});
    onEnd("You disconnected");
  }

  function pickQuality(q: keyof typeof QUALITY) {
    setQuality(q);
    api.viewerQuality(QUALITY[q].kbps, QUALITY[q].fps).catch(() => {});
  }

  const saved = device.savedComputers.some((c) => c.fingerprint === hostFingerprint);
  const canSave = !!(info?.accessCode && hostFingerprint) && !saved;
  async function saveComputer() {
    if (!info?.accessCode || !hostFingerprint) return;
    try {
      setDevice(await api.saveComputer(info.hostName, hostFingerprint, info.accessCode, meta.address));
      setSaveMsg("Saved. Ask them to choose \"Trust this device\" so you can connect with the PIN.");
    } catch (e) {
      setSaveMsg(String(e));
    }
  }

  const d = decoder.current?.stats;
  return (
    <div className="viewer">
      <div className="viewer-bar">
        <strong>{info?.hostName ?? "Connecting…"}</strong>
        {info && info.monitors.length > 1 && (
          <select
            value={info.activeMonitor}
            onChange={(e) => api.viewerSelectMonitor(Number(e.target.value)).catch(() => {})}
          >
            {info.monitors.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} ({m.width}×{m.height})
              </option>
            ))}
          </select>
        )}
        <select value={quality} onChange={(e) => pickQuality(e.target.value as keyof typeof QUALITY)}>
          {Object.entries(QUALITY).map(([k, q]) => (
            <option key={k} value={k}>
              {q.label}
            </option>
          ))}
        </select>
        {viewOnly && <span className="pill">View only</span>}
        {verification && (
          <span
            className="small muted"
            title="The other computer shows a security code too. If the two codes differ, disconnect: someone may be intercepting the connection."
          >
            Security code <span className="mono">{verification}</span>
          </span>
        )}
        {canSave && (
          <button
            onClick={saveComputer}
            title="Remember this computer so you can connect later with its PIN (it must trust this device too)"
          >
            Save this computer
          </button>
        )}
        {saveMsg && <span className="small muted">{saveMsg}</span>}
        <span className="spacer" />
        <button onClick={() => setShowStats(!showStats)}>{showStats ? "Hide stats" : "Stats"}</button>
        <button onClick={toggleFullscreen} title="Ctrl+Alt+Shift+F">
          {fullscreen ? "Exit full screen" : "Full screen"}
        </button>
        <button className="danger" onClick={disconnect}>
          Disconnect
        </button>
      </div>
      <canvas ref={canvas} className="remote-screen" tabIndex={0} width={1280} height={720} />
      {showStats && stats && (
        <div className="stats-overlay mono">
          {stats.width}×{stats.height} · {stats.fps.toFixed(0)} fps · {(stats.bitrateKbps / 1000).toFixed(1)} Mbit/s
          <br />
          round trip {stats.rttMs?.toFixed(1) ?? "?"} ms · capture {stats.captureMs.toFixed(1)} · encode{" "}
          {stats.encodeMs.toFixed(1)} · decode {d?.decodeMs.toFixed(1) ?? "?"} ms
          <br />
          dropped {stats.framesDropped}
        </div>
      )}
    </div>
  );
}
