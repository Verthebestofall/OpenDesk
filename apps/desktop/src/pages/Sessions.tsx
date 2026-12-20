import { PageProps } from "../App";
import { NotYet } from "../components/Roadmap";
import { useHost } from "../hostState";
import { api } from "../api";

export function Sessions({ ended }: PageProps) {
  const host = useHost();
  return (
    <>
      <h1>Active Sessions</h1>
      <section className="card">
        {host.phase === "live" ? (
          <>
            <p>
              <strong>{host.viewerName}</strong> is connected to this computer
              {host.viewOnly ? " (view only)" : ""}.
            </p>
            {host.stats && (
              <p className="muted mono small">
                {host.stats.fps.toFixed(0)} fps · {(host.stats.bitrateKbps / 1000).toFixed(1)} Mbit/s · encode{" "}
                {host.stats.encodeMs.toFixed(1)} ms · round trip {host.stats.rttMs?.toFixed(1) ?? "?"} ms
              </p>
            )}
            <button className="danger" onClick={() => api.hostStop()}>
              Disconnect
            </button>
          </>
        ) : (
          <p className="muted">No one is connected to this computer.</p>
        )}
        {host.lastReason && <p className="muted small">Last session: {host.lastReason}</p>}
        {ended && <p className="muted small">Your last remote session: {ended}</p>}
      </section>
      <section className="card">
        <h2>Connection history</h2>
        <p className="muted">Empty.</p>
        <NotYet phase="Phase 5">Recorded history of past connections.</NotYet>
      </section>
    </>
  );
}
