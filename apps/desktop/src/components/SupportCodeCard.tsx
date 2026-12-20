import { useEffect, useState } from "react";
import { api, DeviceInfo, SupportCode } from "../api";
import { useHost } from "../hostState";

/** Generates a one-time code and registers it so someone can connect with it. */
export function SupportCodeCard({ device }: { device: DeviceInfo }) {
  const [code, setCode] = useState<SupportCode | null>(null);
  const [now, setNow] = useState(Date.now());
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const host = useHost();

  useEffect(() => {
    if (!code) return;
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, [code]);

  // A finished or declined session uses up the code.
  useEffect(() => {
    if (host.phase === "idle" && code && host.lastReason) setCode(null);
  }, [host.phase]);

  const remaining = code ? Math.max(0, Math.round((code.expiresAtMs - now) / 1000)) : 0;
  const expired = code !== null && remaining === 0;

  async function generate() {
    setCopied(false);
    setError(null);
    await api.hostStop().catch(() => {});
    const c = await api.generateSupportCode();
    try {
      await api.hostStart(c.code, device);
      setCode(c);
      setNow(Date.now());
    } catch (e) {
      setError(String(e));
      await api.cancelSupportCode();
    }
  }

  async function cancel() {
    await api.hostStop().catch(() => {});
    await api.cancelSupportCode();
    setCode(null);
  }

  async function copy() {
    if (!code) return;
    await navigator.clipboard.writeText(code.code.replace(/ /g, ""));
    setCopied(true);
  }

  if (host.phase === "live") {
    return <p className="muted">A session is running. End it from the red bar at the top.</p>;
  }

  if (!code || expired) {
    return (
      <div className="code-card">
        {expired && <p className="muted">That code expired.</p>}
        {error && <p className="err-text">{error}</p>}
        <button className="primary" onClick={generate}>
          Generate support code
        </button>
        <p className="muted small">
          Codes are 12 digits, last 5 minutes, work once, and every connection still needs your
          approval.
        </p>
      </div>
    );
  }

  const m = Math.floor(remaining / 60);
  const s = String(remaining % 60).padStart(2, "0");
  return (
    <div className="code-card">
      <div className="code" aria-label="support code">
        {code.code}
      </div>
      {host.builtin && host.lanIp && (
        <div>
          Address: <span className="mono">{host.lanIp}</span>
        </div>
      )}
      <div className="muted">
        Waiting for them to connect · expires in {m}:{s}
      </div>
      {host.builtin && (
        <p className="muted small">
          They enter the code and this address in OpenDesk on a computer on the same network.
        </p>
      )}
      <div className="row">
        <button onClick={copy}>{copied ? "Copied" : "Copy"}</button>
        <button onClick={generate}>New code</button>
        <button className="danger" onClick={cancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}
