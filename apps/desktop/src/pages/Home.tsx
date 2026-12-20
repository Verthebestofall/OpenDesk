import { PageProps } from "../App";
import { ConnectCard } from "../components/ConnectCard";
import { SupportCodeCard } from "../components/SupportCodeCard";

export function Home({ device, go, startViewer, ended }: PageProps) {
  return (
    <>
      <h1>Welcome</h1>
      {ended && <div className="toast ok">Session ended: {ended}</div>}
      <div className="grid">
        <section className="card">
          <h2>This computer</h2>
          <div className="device-line">
            <strong>{device.name}</strong>
            <span className="mono muted">{device.shortId}</span>
          </div>
          <div className="pill-row">
            <span className={`pill ${device.unattendedEnabled ? "on" : ""}`}>
              Unattended access {device.unattendedEnabled ? "on" : "off"}
            </span>
            <span className={`pill ${device.hasPin ? "on" : ""}`}>
              PIN {device.hasPin ? "set" : "not set"}
            </span>
          </div>
          <button onClick={() => go("devices")}>Manage this device</button>
        </section>

        <section className="card">
          <h2>Get help</h2>
          <p className="muted">Share a one-time code with someone you trust.</p>
          <SupportCodeCard device={device} />
        </section>

        <section className="card wide">
          <h2>Connect to a computer</h2>
          <ConnectCard device={device} onConnected={startViewer} />
        </section>
      </div>
    </>
  );
}
