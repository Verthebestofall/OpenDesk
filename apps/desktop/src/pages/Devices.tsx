import { useState } from "react";
import { api } from "../api";
import { PageProps } from "../App";
import { NotYet } from "../components/Roadmap";

export function Devices({ device, setDevice }: PageProps) {
  const [name, setName] = useState(device.name);
  const [pin, setPin] = useState("");
  const [pin2, setPin2] = useState("");
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [consentOpen, setConsentOpen] = useState(false);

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
      <h1>My Devices</h1>
      {msg && <div className={`toast ${msg.ok ? "ok" : "err"}`}>{msg.text}</div>}

      <section className="card">
        <h2>This computer</h2>
        <label>
          Device name
          <div className="row">
            <input value={name} maxLength={64} onChange={(e) => setName(e.target.value)} />
            <button
              disabled={name.trim() === device.name}
              onClick={() => run(() => api.renameDevice(name), "Name saved")}
            >
              Save
            </button>
          </div>
        </label>
        <p className="muted small mono">Device ID {device.id}</p>
      </section>

      <section className="card">
        <h2>Unattended access PIN</h2>
        <p className="muted">
          At least 6 digits. Stored only as an Argon2id hash, never as the PIN itself.
        </p>
        <div className="row">
          <input
            type="password"
            inputMode="numeric"
            placeholder={device.hasPin ? "New PIN" : "PIN"}
            value={pin}
            onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))}
          />
          <input
            type="password"
            inputMode="numeric"
            placeholder="Repeat PIN"
            value={pin2}
            onChange={(e) => setPin2(e.target.value.replace(/\D/g, ""))}
          />
          <button
            disabled={!pin || pin !== pin2}
            onClick={() =>
              run(async () => {
                const d = await api.setPin(pin);
                setPin("");
                setPin2("");
                return d;
              }, "PIN saved")
            }
          >
            {device.hasPin ? "Change PIN" : "Set PIN"}
          </button>
          {device.hasPin && (
            <button className="danger" onClick={() => run(api.clearPin, "PIN removed")}>
              Remove PIN
            </button>
          )}
        </div>
        {pin && pin2 && pin !== pin2 && <p className="err-text small">PINs don't match</p>}

        <div className="toggle-row">
          <div>
            <strong>Allow unattended access</strong>
            <p className="muted small">
              Lets your other trusted devices connect with the PIN without someone approving at
              this screen.
            </p>
          </div>
          {device.unattendedEnabled ? (
            <button className="danger" onClick={() => run(() => api.setUnattended(false, false), "Unattended access turned off")}>
              Turn off
            </button>
          ) : (
            <button disabled={!device.hasPin} onClick={() => setConsentOpen(true)}>
              Turn on…
            </button>
          )}
        </div>
        <NotYet phase="Phase 5">
          This saves your choice; incoming unattended connections are not accepted yet.
        </NotYet>
      </section>

      <section className="card">
        <h2>Trusted devices</h2>
        <p className="muted">No other devices yet.</p>
        <NotYet phase="Phase 5">Pairing and revoking trusted devices.</NotYet>
      </section>

      {consentOpen && (
        <div className="modal-back" role="dialog" aria-modal="true">
          <div className="modal">
            <h2>Turn on unattended access?</h2>
            <p>
              Anyone with one of your trusted devices <em>and</em> your PIN will be able to see and
              control this computer without someone here approving it. A visible indicator always
              shows while a session is active, and you can turn this off at any time.
            </p>
            <div className="row end">
              <button onClick={() => setConsentOpen(false)}>Cancel</button>
              <button
                className="primary"
                onClick={() => {
                  setConsentOpen(false);
                  run(() => api.setUnattended(true, true), "Unattended access turned on");
                }}
              >
                I understand, turn on
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
