import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, SavedComputer, UnattendedStatus } from "../api";
import { PageProps } from "../App";
import { openViewer } from "../components/ConnectCard";
import { NotYet } from "../components/Roadmap";

function fmtDate(ms: number) {
  return new Date(ms).toLocaleDateString();
}

export function Devices({ device, setDevice, startViewer }: PageProps) {
  const [status, setStatus] = useState<UnattendedStatus | null>(null);
  const [connectTo, setConnectTo] = useState<SavedComputer | null>(null);
  const [connectPin, setConnectPin] = useState("");
  const [connecting, setConnecting] = useState<string | null>(null);

  useEffect(() => {
    // Trust can change from the sharing bar; refresh when this page opens.
    api.deviceInfo().then(setDevice).catch(() => {});
    api.unattendedStatus().then(setStatus).catch(() => {});
    const un = listen<UnattendedStatus>("unattended", ({ payload }) => setStatus(payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  async function connectSaved() {
    if (!connectTo) return;
    setConnecting("Connecting…");
    try {
      await openViewer(
        connectTo.accessCode,
        device.signalingUrl === "" ? connectTo.address : "",
        startViewer,
        () => setConnecting("Checking the PIN…"),
        { pin: connectPin, fingerprint: connectTo.fingerprint },
      );
      setConnectTo(null);
      setConnecting(null);
    } catch (e) {
      setConnecting(e instanceof Error ? e.message : String(e));
    } finally {
      setConnectPin("");
    }
  }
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
        <p className="muted small">
          Works while you're signed in and OpenDesk is running (turn on "Start OpenDesk when I
          sign in" in Settings to survive a restart).
        </p>
        <NotYet phase="Phase 5">
          Reaching the sign-in screen, the lock screen and administrator (UAC) prompts. These
          need a Windows service, which is not built yet.
        </NotYet>
        {device.unattendedEnabled && device.accessCode && (
          <div className="access-code">
            <p>
              Access code <strong className="mono">{device.accessCode}</strong>
              {device.lanIp && device.signalingUrl === "" && (
                <span className="muted"> · address {device.lanIp}</span>
              )}
            </p>
            <p className="muted small">
              {status?.listening
                ? "Listening for your trusted devices."
                : status?.error
                  ? `Not listening: ${status.error}. Retrying.`
                  : "Starting…"}
            </p>
          </div>
        )}
      </section>

      <section className="card">
        <h2>Devices trusted by this computer</h2>
        <p className="muted small">
          A device becomes trusted when someone connects from it with a support code and you
          choose "Trust this device" in the sharing bar. It still needs the PIN.
        </p>
        {device.trustedDevices.length === 0 ? (
          <p className="muted">None yet.</p>
        ) : (
          <ul className="list">
            {device.trustedDevices.map((t) => (
              <li key={t.fingerprint} className="row">
                <span>
                  <strong>{t.name}</strong>
                  <span className="muted small"> · added {fmtDate(t.addedMs)}</span>
                  <br />
                  <span className="muted small mono" title="Certificate fingerprint">
                    {t.fingerprint.slice(8, 31)}…
                  </span>
                </span>
                <span className="spacer" />
                <button
                  className="danger"
                  onClick={() => run(() => api.removeTrustedDevice(t.fingerprint), "Device removed")}
                >
                  Remove
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="card">
        <h2>My computers</h2>
        <p className="muted small">
          Computers you saved while viewing them ("Save this computer" in the viewer). Connect
          with their PIN, no one needs to be there.
        </p>
        {device.savedComputers.length === 0 ? (
          <p className="muted">None yet.</p>
        ) : (
          <ul className="list">
            {device.savedComputers.map((c) => (
              <li key={c.fingerprint} className="row">
                <span>
                  <strong>{c.name}</strong>
                  <span className="muted small mono"> · {c.accessCode.replace(/(\d{4})(?=\d)/g, "$1 ")}</span>
                  {c.address && <span className="muted small"> · {c.address}</span>}
                </span>
                <span className="spacer" />
                <button
                  className="primary"
                  onClick={() => {
                    setConnectTo(c);
                    setConnecting(null);
                  }}
                >
                  Connect
                </button>
                <button
                  className="danger"
                  onClick={() => run(() => api.removeSavedComputer(c.fingerprint), "Computer removed")}
                >
                  Remove
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      {connectTo && (
        <div className="modal-back" role="dialog" aria-modal="true">
          <div className="modal">
            <h2>Connect to {connectTo.name}</h2>
            <p className="muted">Enter that computer's unattended access PIN.</p>
            <input
              type="password"
              inputMode="numeric"
              autoFocus
              placeholder="PIN"
              value={connectPin}
              onChange={(e) => setConnectPin(e.target.value.replace(/\D/g, ""))}
              onKeyDown={(e) => e.key === "Enter" && connectPin.length >= 6 && connectSaved()}
            />
            {connecting && <p className="muted">{connecting}</p>}
            <div className="row end">
              <button onClick={() => setConnectTo(null)}>Cancel</button>
              <button className="primary" disabled={connectPin.length < 6} onClick={connectSaved}>
                Connect
              </button>
            </div>
          </div>
        </div>
      )}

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
