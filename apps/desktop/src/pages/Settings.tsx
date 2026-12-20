import { useState } from "react";
import { api, Theme } from "../api";
import { PageProps } from "../App";

export function SettingsPage({ device, setDevice }: PageProps) {
  const [url, setUrl] = useState(device.signalingUrl);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);

  const run = async (f: () => Promise<typeof device>, ok: string) => {
    try {
      setDevice(await f());
      setMsg({ ok: true, text: ok });
    } catch (e) {
      setMsg({ ok: false, text: String(e) });
    }
  };

  return (
    <>
      <h1>Settings</h1>
      {msg && <div className={`toast ${msg.ok ? "ok" : "err"}`}>{msg.text}</div>}
      <section className="card">
        <h2>Appearance</h2>
        <div className="seg">
          {(["system", "light", "dark"] as Theme[]).map((t) => (
            <button
              key={t}
              className={device.theme === t ? "active" : ""}
              onClick={() => run(() => api.setTheme(t), "Theme saved")}
            >
              {t[0].toUpperCase() + t.slice(1)}
            </button>
          ))}
        </div>
      </section>
      <section className="card">
        <h2>Signaling server</h2>
        <p className="muted">
          The server that introduces your computers to each other. Run your own with Docker — see
          the self-hosting guide.
        </p>
        <div className="row">
          <input value={url} onChange={(e) => setUrl(e.target.value)} />
          <button
            disabled={url === device.signalingUrl}
            onClick={() => run(() => api.setSignalingUrl(url), "Server saved")}
          >
            Save
          </button>
        </div>
      </section>
    </>
  );
}
