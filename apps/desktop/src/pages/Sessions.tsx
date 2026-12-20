import { NotYet } from "../components/Roadmap";

export function Sessions() {
  return (
    <>
      <h1>Active Sessions</h1>
      <section className="card">
        <p className="muted">No one is connected to this computer, and you are not connected to any other.</p>
        <NotYet phase="Phase 3">
          Live sessions, the always-visible "being viewed" indicator, and one-click disconnect.
        </NotYet>
      </section>
      <section className="card">
        <h2>Connection history</h2>
        <p className="muted">Empty.</p>
        <NotYet phase="Phase 5">Recorded history of past connections.</NotYet>
      </section>
    </>
  );
}
