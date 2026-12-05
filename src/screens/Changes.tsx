import { useState } from "react";

import { api, errorText } from "../api";
import type { ChangeStatus, Snapshot, Urgency } from "../api";
import { when } from "../format";

const STATUS_TEXT: Record<ChangeStatus, string> = {
  New: "Waiting to be planned",
  Planned: "Planned",
  Done: "Done",
  Rejected: "Rejected",
};

/** Ask for a change, and see every change asked for so far. */
export function Changes(props: { snapshot: Snapshot; onAdded: () => void }) {
  const [text, setText] = useState("");
  const [urgency, setUrgency] = useState<Urgency>("Backlog");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const add = async () => {
    setBusy(true);
    setError(null);
    try {
      await (await api()).addChangeRequest(text, urgency);
      setText("");
      setUrgency("Backlog");
      props.onAdded();
    } catch (e) {
      setError(errorText(e));
    }
    setBusy(false);
  };

  const requests = [...props.snapshot.change_requests].sort(
    (a, b) => b.created_at - a.created_at,
  );

  return (
    <div className="page">
      <header className="page-head">
        <h1>Change requests</h1>
        <p className="soft">
          A new feature, an upgrade or a bug: each one enters as a change
          request and never interrupts work that is already running.
        </p>
      </header>

      <form
        className="stack"
        style={{ maxWidth: 680 }}
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <div className="field">
          <label htmlFor="change-text">What should change?</label>
          <textarea
            id="change-text"
            className="input"
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>

        <fieldset className="stack tight" style={{ border: 0, margin: 0, padding: 0 }}>
          <legend className="label" style={{ padding: 0, marginBottom: 8 }}>
            How soon?
          </legend>
          <label className="radio-card">
            <input
              type="radio"
              name="urgency"
              checked={urgency === "Backlog"}
              onChange={() => setUrgency("Backlog")}
            />
            <span>
              <strong>Backlog</strong>
              <br />
              <span className="soft small">Planned in order with the other requests.</span>
            </span>
          </label>
          <label className="radio-card">
            <input
              type="radio"
              name="urgency"
              checked={urgency === "Immediate"}
              onChange={() => setUrgency("Immediate")}
            />
            <span>
              <strong>Immediate</strong>
              <br />
              <span className="soft small">Takes the next free slot, ahead of the backlog.</span>
            </span>
          </label>
        </fieldset>

        {error && (
          <p className="status bad" role="alert">
            <span className="dot bad" />
            <span>The request was not added. {error}</span>
          </p>
        )}
        <div>
          <button className="btn primary" type="submit" disabled={busy || !text.trim()}>
            Add request
          </button>
        </div>
      </form>

      <section className="stack tight">
        <h2>Requests so far</h2>
        {requests.length === 0 ? (
          <p className="soft">None yet. Add the first one above.</p>
        ) : (
          <ul className="items">
            {requests.map((r) => (
              <li key={r.id} className="stack tight">
                <span style={{ whiteSpace: "pre-wrap", maxWidth: "68ch" }}>{r.text}</span>
                <span className="row small soft">
                  <span className={`tag ${r.urgency === "Immediate" ? "urgent" : ""}`}>
                    {r.urgency}
                  </span>
                  <span>{STATUS_TEXT[r.status]}</span>
                  <span>{when(r.created_at)}</span>
                </span>
              </li>
            ))}
          </ul>
        )}
        <p className="later">
          Requests are saved here. Working out what each one affects, showing
          its cost and turning it into work packages are not built yet.
        </p>
      </section>
    </div>
  );
}
