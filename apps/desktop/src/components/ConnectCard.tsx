import { useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { api, DeviceInfo, ViewerEvent } from "../api";
import { StreamDecoder } from "../video";

export interface ViewerSink {
  frame: (b: ArrayBuffer) => void;
  event: (e: ViewerEvent) => void;
}

/** What the viewer needs to know about how it connected (to offer "Save this computer"). */
export interface ConnectionMeta {
  address: string;
  unattended: boolean;
}

export type StartViewer = (attach: (sink: ViewerSink) => void, meta: ConnectionMeta) => void;

/**
 * Connects to another computer and hands the stream to the viewer. Anything that
 * arrives before the viewer mounts is buffered. Throws with a readable message.
 */
export async function openViewer(
  code: string,
  address: string,
  startViewer: StartViewer,
  onWaiting: () => void,
  unattended?: { pin: string; fingerprint: string },
) {
  if (!StreamDecoder.supported()) {
    throw new Error(
      "This system's WebView can't decode video (WebCodecs missing). Update Windows/WebView2.",
    );
  }
  let sink: ViewerSink | null = null;
  const early: ArrayBuffer[] = [];
  const earlyEv: ViewerEvent[] = [];
  const frames = new Channel<ArrayBuffer>();
  frames.onmessage = (b) => (sink ? sink.frame(b) : early.push(b));
  const events = new Channel<ViewerEvent>();
  events.onmessage = (e) => {
    if (e.kind === "waiting") onWaiting();
    else if (sink) sink.event(e);
    else earlyEv.push(e);
  };
  await api.viewerConnect(code, address, events, frames, unattended);
  startViewer(
    (s) => {
      sink = s;
      earlyEv.forEach((e) => s.event(e));
      early.forEach((b) => s.frame(b));
    },
    { address, unattended: !!unattended },
  );
}

/** Enter someone's code (and address, on a local network) to see their screen. */
export function ConnectCard({
  device,
  onConnected,
}: {
  device: DeviceInfo;
  onConnected: StartViewer;
}) {
  const [code, setCode] = useState("");
  const [address, setAddress] = useState(localStorage.getItem("lastAddress") ?? "");
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const builtin = device.signalingUrl === "";
  const digits = code.replace(/\D/g, "");

  async function connect() {
    setBusy(true);
    setStatus("Connecting…");
    localStorage.setItem("lastAddress", address);
    try {
      await openViewer(digits, builtin ? address : "", onConnected, () =>
        setStatus("Waiting for them to click Allow…"),
      );
      setStatus(null);
      setCode("");
    } catch (e) {
      setStatus(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div>
      <div className="row">
        <input
          placeholder="Their 12-digit code"
          value={code}
          onChange={(e) => setCode(e.target.value)}
          inputMode="numeric"
        />
        {builtin && (
          <input
            placeholder="Their address, e.g. 192.168.1.20"
            value={address}
            onChange={(e) => setAddress(e.target.value)}
          />
        )}
        <button
          className="primary"
          disabled={busy || digits.length !== 12 || (builtin && !address.trim())}
          onClick={connect}
        >
          Connect
        </button>
      </div>
      {status && <p className="muted">{status}</p>}
    </div>
  );
}
