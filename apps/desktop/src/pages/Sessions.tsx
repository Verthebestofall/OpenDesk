import { useEffect, useState } from "react";
import { PageProps } from "../App";
import { useHost } from "../hostState";
import { api, HistoryEntry } from "../api";

function fmtDuration(s: number) {
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
}

export function Sessions({ ended }: PageProps) {
  const host = useHost();
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  useEffect(() => {
    api.listHistory().then(setHistory).catch(() => {});
  }, [host.phase, ended]);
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
        <div className="row">
          <h2>Connection history</h2>
          <span className="spacer" />
          {history.length > 0 && (
            <button onClick={() => api.clearHistory().then(() => setHistory([]))}>Clear</button>
          )}
        </div>
        <p className="muted small">Kept only on this computer, last 200 connections.</p>
        {history.length === 0 ? (
          <p className="muted">Empty.</p>
        ) : (
          <table className="history">
            <thead>
              <tr>
                <th>When</th>
                <th>Direction</th>
                <th>Who</th>
                <th>How</th>
                <th>Length</th>
                <th>Ended</th>
              </tr>
            </thead>
            <tbody>
              {history.map((h, i) => (
                <tr key={i}>
                  <td>{new Date(h.startedMs).toLocaleString()}</td>
                  <td>{h.direction === "incoming" ? "Into this computer" : "From this computer"}</td>
                  <td>{h.peerName || "?"}</td>
                  <td>{h.kind === "unattended" ? "Unattended" : "Support code"}</td>
                  <td>{fmtDuration(h.durationSecs)}</td>
                  <td>{h.ended}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </>
  );
}
