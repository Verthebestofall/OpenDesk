import { DeviceInfo } from "../api";

export function About({ device }: { device: DeviceInfo }) {
  return (
    <>
      <h1>About</h1>
      <section className="card">
        <h2>OpenDesk Remote {device.version}</h2>
        <p>
          A free, open-source, standalone remote desktop app. No browser, no extension, no
          account, no telemetry.
        </p>
        <p className="warn">
          Pre-release. Viewing, control, clipboard and unattended access work, but the app has
          not had an independent security review yet. Treat it as a preview until 1.0.
        </p>
        <p className="muted small">Licensed under the GNU AGPL v3.</p>
      </section>
    </>
  );
}
