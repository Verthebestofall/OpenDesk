import { useEffect, useState } from "react";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { api, Theme } from "../api";
import { PageProps } from "../App";
import { runCheck } from "../components/UpdateBanner";
import { NotYet } from "../components/Roadmap";

export function SettingsPage({ device, setDevice, update, setUpdate }: PageProps) {
  const [url, setUrl] = useState(device.signalingUrl);
  const [ice, setIce] = useState(device.iceServers);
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
        <h2>Connection server</h2>
        <p className="muted">
          The server that introduces two computers to each other. Leave it empty to use the one
          built into OpenDesk, which works on your local network. For connections over the
          internet, run your own with Docker (see the self-hosting guide) and enter its wss://
          address here.
        </p>
        <div className="row">
          <input value={url} placeholder="Built-in (local network)" onChange={(e) => setUrl(e.target.value)} />
          <button
            disabled={url === device.signalingUrl}
            onClick={() => run(() => api.setSignalingUrl(url), "Server saved")}
          >
            Save
          </button>
        </div>
      </section>
      <section className="card">
        <h2>Sessions</h2>
        <label className="row">
          <input
            type="checkbox"
            checked={device.syncClipboard}
            onChange={(e) =>
              run(() => api.setSyncClipboard(e.target.checked), e.target.checked ? "Clipboard sync on" : "Clipboard sync off")
            }
          />
          Share copied text between the two computers during a session
        </label>
      </section>
      <section className="card">
        <h2>NAT traversal (STUN / TURN)</h2>
        <p className="muted">
          Needed to connect across the internet. Empty means local network only, and no outside
          server learns your address. Example: stun:stun.example.org:3478 or your own coturn.
        </p>
        <div className="row">
          <input value={ice} placeholder="None" onChange={(e) => setIce(e.target.value)} />
          <button
            disabled={ice === device.iceServers}
            onClick={() => run(() => api.setIceServers(ice), "Saved")}
          >
            Save
          </button>
        </div>
      </section>
      <section className="card">
        <h2>Video</h2>
        <p className="muted small">
          Screen capture uses DXGI Desktop Duplication on Windows. Video is H.264 (OpenH264,
          on the CPU) tuned for screen content and low delay; quality adapts to the network on
          its own, and you can pick a preset in the viewer.
        </p>
        <NotYet phase="Phase 6">
          Hardware encoding on the graphics card (NVENC, Quick Sync, AMF), for lower CPU use and
          delay at 1440p and 4K.
        </NotYet>
      </section>
      <StartupCard />
      <section className="card">
        <h2>Updates</h2>
        <p className="muted">
          OpenDesk checks GitHub for a new release each time it starts. Updates are signed, and
          the app refuses any installer whose signature doesn't match.
        </p>
        <label className="row">
          <input
            type="checkbox"
            checked={device.autoUpdate}
            onChange={(e) =>
              run(
                () => api.setAutoUpdate(e.target.checked),
                e.target.checked ? "Automatic updates on" : "Automatic updates off",
              )
            }
          />
          Install updates automatically
        </label>
        <div className="row">
          <button
            disabled={["checking", "downloading", "installing"].includes(update.kind)}
            onClick={() => runCheck(false, setUpdate)}
          >
            Check for updates
          </button>
          <span className="muted small">
            {update.kind === "checking" && "Checking…"}
            {update.kind === "none" && `You have the newest version (${device.version}).`}
          </span>
        </div>
      </section>
    </>
  );
}

/** Opt-in: start OpenDesk (minimized) when you sign in, so unattended access works after a restart. */
function StartupCard() {
  const [on, setOn] = useState<boolean | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    isEnabled().then(setOn).catch((e) => setErr(String(e)));
  }, []);
  return (
    <section className="card">
      <h2>Startup</h2>
      <label className="row">
        <input
          type="checkbox"
          disabled={on === null}
          checked={!!on}
          onChange={async (e) => {
            const want = e.target.checked;
            try {
              await (want ? enable() : disable());
              setOn(await isEnabled());
              setErr(null);
            } catch (x) {
              setErr(String(x));
            }
          }}
        />
        Start OpenDesk when I sign in to this computer
      </label>
      <p className="muted small">
        Off by default. Useful with unattended access: your computer is reachable again after a
        restart once you sign in. It starts minimized and stays visible on the taskbar.
      </p>
      {err && <p className="err-text small">{err}</p>}
    </section>
  );
}
