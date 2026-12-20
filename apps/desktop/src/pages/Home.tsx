import { PageProps } from "../App";
import { NotYet } from "../components/Roadmap";
import { SupportCodeCard } from "../components/SupportCodeCard";

export function Home({ device, go }: PageProps) {
  return (
    <>
      <h1>Welcome</h1>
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
          <SupportCodeCard />
        </section>

        <section className="card wide">
          <h2>Connect to a computer</h2>
          <div className="row">
            <input placeholder="Support code, e.g. 4829 1037 5521" disabled />
            <button className="primary" disabled>
              Connect
            </button>
          </div>
          <NotYet phase="Phases 3–4">
            Connecting needs screen streaming and the WebRTC link, which are not built yet.
          </NotYet>
        </section>
      </div>
    </>
  );
}
