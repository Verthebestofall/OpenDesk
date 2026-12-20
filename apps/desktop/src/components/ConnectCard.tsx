import { useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { api, DeviceInfo, ViewerEvent } from "../api";
import { StreamDecoder } from "../video";

export interface ViewerSink {
  frame: (b: ArrayBuffer) => void;
  event: (e: ViewerEvent) => void;
}

/** Enter someone's code (and address, on a local network) to see their screen. */
export function ConnectCard({
  device,
  onConnected,
}: {
  device: DeviceInfo;
  onConnected: (attach: (sink: ViewerSink) => void) => void;
}) {
  const [code, setCode] = useState("");
  const [address, setAddress] = useState(localStorage.getItem("lastAddress") ?? "");
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const builtin = device.signalingUrl === "";
  const digits = code.replace(/\D/g, "");

  async function connect() {
    if (!StreamDecoder.supported()) {
      setStatus("This system's WebView can't decode video (WebCodecs missing). Update Windows/WebView2.");
      return;
    }
    setBusy(true);
    setStatus("Connecting…");
    localStorage.setItem("lastAddress", address);
    // Buffer anything that arrives before the viewer mounts.
    let sink: ViewerSink | null = null;
    const early: ArrayBuffer[] = [];
    const earlyEv: ViewerEvent[] = [];
    const frames = new Channel<ArrayBuffer>();
    frames.onmessage = (b) => (sink ? sink.frame(b) : early.push(b));
    const events = new Channel<ViewerEvent>();
    events.onmessage = (e) => {
      if (e.kind === "waiting") setStatus("Waiting for them to click Allow…");
      else if (sink) sink.event(e);
      else earlyEv.push(e);
    };
    try {
      await api.viewerConnect(digits, address, device, events, frames);
      setStatus(null);
      setCode("");
      onConnected((s) => {
        sink = s;
        earlyEv.forEach((e) => s.event(e));
        early.forEach((b) => s.frame(b));
      });
    } catch (e) {
      setStatus(String(e));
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
