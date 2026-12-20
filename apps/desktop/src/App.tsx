import { useEffect, useState } from "react";
import { api, DeviceInfo, Theme } from "./api";
import { Home } from "./pages/Home";
import { Devices } from "./pages/Devices";
import { Support } from "./pages/Support";
import { Sessions } from "./pages/Sessions";
import { SettingsPage } from "./pages/Settings";
import { About } from "./pages/About";
import { runCheck, UpdateBanner } from "./components/UpdateBanner";
import { UpdateState } from "./updater";
import { HostOverlay, HostProvider } from "./hostState";
import { Viewer } from "./components/Viewer";
import { ConnectionMeta, StartViewer, ViewerSink } from "./components/ConnectCard";

export type Page = "home" | "devices" | "support" | "sessions" | "settings" | "about";

const NAV: { id: Page; label: string; icon: string }[] = [
  { id: "home", label: "Home", icon: "⌂" },
  { id: "devices", label: "My Devices", icon: "▣" },
  { id: "support", label: "Remote Support", icon: "⇄" },
  { id: "sessions", label: "Active Sessions", icon: "◉" },
  { id: "settings", label: "Settings", icon: "⚙" },
  { id: "about", label: "About", icon: "ⓘ" },
];

function applyTheme(theme: Theme) {
  const dark =
    theme === "dark" ||
    (theme === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

export default function App() {
  const [page, setPage] = useState<Page>("home");
  const [device, setDevice] = useState<DeviceInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateState>({ kind: "idle" });
  const [viewer, setViewer] = useState<{
    attach: (s: ViewerSink) => void;
    meta: ConnectionMeta;
  } | null>(null);
  const [ended, setEnded] = useState<string | null>(null);

  useEffect(() => {
    api.deviceInfo().then(setDevice).catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    applyTheme(device?.theme ?? "system");
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => applyTheme(device?.theme ?? "system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [device?.theme]);

  if (error) return <div className="fatal">Could not start: {error}</div>;
  if (!device) return <div className="fatal">Loading…</div>;

  const startViewer: StartViewer = (attach, meta) => {
    setEnded(null);
    setViewer({ attach, meta });
  };
  const props = { device, setDevice, go: setPage, update, setUpdate, startViewer, ended };

  if (viewer) {
    return (
      <HostProvider>
        <Viewer
          register={viewer.attach}
          meta={viewer.meta}
          device={device}
          setDevice={setDevice}
          onEnd={(reason) => {
            setViewer(null);
            setEnded(reason);
          }}
        />
      </HostProvider>
    );
  }

  return (
    <HostProvider>
    <div className="shell">
      <nav className="sidebar">
        <div className="brand">
          <span className="logo">◧</span> OpenDesk
        </div>
        {NAV.map((n) => (
          <button
            key={n.id}
            className={`nav ${page === n.id ? "active" : ""}`}
            onClick={() => setPage(n.id)}
          >
            <span className="nav-icon">{n.icon}</span>
            {n.label}
          </button>
        ))}
        <div className="sidebar-foot">
          <div>v{device.version} · pre-release</div>
          <button
            className="update-btn"
            disabled={["checking", "downloading", "installing"].includes(update.kind)}
            onClick={() => runCheck(true, setUpdate)}
          >
            {update.kind === "checking"
              ? "Checking…"
              : update.kind === "downloading" || update.kind === "installing"
                ? "Updating…"
                : update.kind === "none"
                  ? "Up to date ✓"
                  : "Check for updates"}
          </button>
        </div>
      </nav>
      <main className="content">
        <HostOverlay />
        <UpdateBanner auto={device.autoUpdate} state={update} setState={setUpdate} />
        {page === "home" && <Home {...props} />}
        {page === "devices" && <Devices {...props} />}
        {page === "support" && <Support {...props} />}
        {page === "sessions" && <Sessions {...props} />}
        {page === "settings" && <SettingsPage {...props} />}
        {page === "about" && <About device={device} />}
      </main>
    </div>
    </HostProvider>
  );
}

export interface PageProps {
  device: DeviceInfo;
  setDevice: (d: DeviceInfo) => void;
  go: (p: Page) => void;
  update: UpdateState;
  setUpdate: (s: UpdateState) => void;
  startViewer: StartViewer;
  /** Why the last viewer session ended, if one just did. */
  ended: string | null;
}
