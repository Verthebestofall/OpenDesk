import { PageProps } from "../App";
import { ConnectCard } from "../components/ConnectCard";
import { SupportCodeCard } from "../components/SupportCodeCard";

export function Support({ device, startViewer, ended }: PageProps) {
  const builtin = device.signalingUrl === "";
  return (
    <>
      <h1>Remote Support</h1>
      {ended && <div className="toast ok">Session ended: {ended}</div>}
      <div className="grid">
        <section className="card">
          <h2>Get help</h2>
          <p className="muted">
            Give this code to the person helping you. You'll be asked to approve before they can
            see your screen.
          </p>
          <SupportCodeCard device={device} />
        </section>
        <section className="card">
          <h2>Give help</h2>
          <ConnectCard device={device} onConnected={startViewer} />
          <p className="muted small">
            {builtin
              ? "Using the connection server built into OpenDesk, which works between computers on the same network. To connect over the internet, set a connection server in Settings."
              : `Using the connection server ${device.signalingUrl}.`}
          </p>
        </section>
      </div>
    </>
  );
}
