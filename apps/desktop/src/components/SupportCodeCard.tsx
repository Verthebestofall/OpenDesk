import { useEffect, useState } from "react";
import { api, SupportCode } from "../api";

export function SupportCodeCard() {
  const [code, setCode] = useState<SupportCode | null>(null);
  const [now, setNow] = useState(Date.now());
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!code) return;
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, [code]);

  const remaining = code ? Math.max(0, Math.round((code.expiresAtMs - now) / 1000)) : 0;
  const expired = code !== null && remaining === 0;

  async function generate() {
    setCopied(false);
    setCode(await api.generateSupportCode());
    setNow(Date.now());
  }

  async function cancel() {
    await api.cancelSupportCode();
    setCode(null);
  }

  async function copy() {
    if (!code) return;
    await navigator.clipboard.writeText(code.code.replace(/ /g, ""));
    setCopied(true);
  }

  if (!code || expired) {
    return (
      <div className="code-card">
        {expired && <p className="muted">That code expired.</p>}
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
      <div className="muted">
        Expires in {m}:{s}
      </div>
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
