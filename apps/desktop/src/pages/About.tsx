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
          Pre-release: remote viewing and control are not built yet. Don't rely on this for real
          remote access until a 1.0 release has passed a security review.
        </p>
        <p className="muted small">Licensed under the GNU AGPL v3.</p>
      </section>
    </>
  );
}
