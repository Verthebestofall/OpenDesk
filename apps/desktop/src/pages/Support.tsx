import { PageProps } from "../App";
import { NotYet } from "../components/Roadmap";
import { SupportCodeCard } from "../components/SupportCodeCard";

export function Support(_: PageProps) {
  return (
    <>
      <h1>Remote Support</h1>
      <div className="grid">
        <section className="card">
          <h2>Get help</h2>
          <p className="muted">
            Give this code to the person helping you. You'll be asked to approve before they can
            see your screen.
          </p>
          <SupportCodeCard />
          <NotYet phase="Phase 4">
            The code is generated and expires locally; announcing it to the signaling server comes
            with internet connectivity.
          </NotYet>
        </section>
        <section className="card">
          <h2>Give help</h2>
          <div className="row">
            <input placeholder="Enter their 12-digit code" disabled />
            <button className="primary" disabled>
              Connect
            </button>
          </div>
          <NotYet phase="Phases 3–4">Viewing and controlling a remote screen.</NotYet>
        </section>
      </div>
    </>
  );
}
