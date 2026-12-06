import type { SeatView, Snapshot } from "../api";
import { plural, toolAndModel, when } from "../format";

/**
 * The seats that exist right now, drawn by who recruited whom, with who is
 * working at this moment and what happened lately.
 */
export function Organisation({ snapshot }: { snapshot: Snapshot }) {
  const seats = snapshot.seats;
  const working = seats.filter((s) => s.working_on).length;
  const known = new Set(seats.map((s) => s.id));
  const roots = seats.filter((s) => !s.recruited_by || !known.has(s.recruited_by));
  const industry = snapshot.industry;
  const adds =
    industry && (industry.extra_roles.length > 0 || industry.extra_evidence.length > 0);

  return (
    <div className="page">
      <header className="page-head">
        <h1>Organisation</h1>
        <p className="soft">
          {plural(seats.length, "seat")}, {working} working now. A seat is one
          role on one part of the product. Each seat is recruited by the seat
          above it.
        </p>
      </header>

      {seats.length === 0 ? (
        <p>No seats yet. Finish setup to appoint the product owner.</p>
      ) : (
        <ul className="tree" aria-label="Seats by who recruited them">
          {roots.map((seat) => (
            <Node key={seat.id} seat={seat} seats={seats} />
          ))}
        </ul>
      )}

      {adds && industry && (
        <section className="stack tight">
          <h2>What the industry adds</h2>
          <dl className="facts wide">
            <dt>Industry</dt>
            <dd>{industry.name}</dd>
            {industry.extra_roles.length > 0 && (
              <>
                <dt>Extra roles</dt>
                <dd>{industry.extra_roles.map((r) => r.title).join(", ")}</dd>
              </>
            )}
            {industry.extra_evidence.length > 0 && (
              <>
                <dt>Extra records</dt>
                <dd>{industry.extra_evidence.join(", ")}</dd>
              </>
            )}
          </dl>
          <p className="later">
            You approved these with the plan. This version does not recruit the
            extra roles or produce the extra records yet.
          </p>
        </section>
      )}

      <section className="stack tight">
        <h2>Recent activity</h2>
        {snapshot.activity.length === 0 ? (
          <p className="soft">Nothing has happened yet.</p>
        ) : (
          <ol className="activity">
            {snapshot.activity.map((event, i) => (
              <li key={`${event.at}-${i}`}>
                <time dateTime={new Date(event.at * 1000).toISOString()}>
                  {when(event.at)}
                </time>
                <span>{event.text}</span>
              </li>
            ))}
          </ol>
        )}
      </section>

      <p className="later">
        The product owner recruits the system architect and a feature owner for
        each feature of the first stage when you approve the plan. Recruiting by
        interview is not built yet, so recruited seats have no model and no work
        in this version.
      </p>
    </div>
  );
}

function Node({ seat, seats }: { seat: SeatView; seats: SeatView[] }) {
  const recruits = seats.filter((s) => s.recruited_by === seat.id);
  return (
    <li>
      <div className={`seat ${seat.working_on ? "at-work" : ""}`}>
        <div className="seat-name">
          <strong>{seat.role_title}</strong>
          {seat.scope !== "product" && <span>{seat.scope}</span>}
        </div>
        <div className="soft small">
          {seat.tool ? toolAndModel(seat.tool, seat.model) : "No model yet"}
        </div>
        <SeatStatus seat={seat} />
      </div>
      {recruits.length > 0 && (
        <ul>
          {recruits.map((s) => (
            <Node key={s.id} seat={s} seats={seats} />
          ))}
        </ul>
      )}
    </li>
  );
}

function SeatStatus({ seat }: { seat: SeatView }) {
  if (seat.working_on) {
    return (
      <div className="working small" role="status">
        <span className="dot" />
        Working now: {seat.working_on.toLowerCase()}
      </div>
    );
  }
  let text = "Free";
  if (seat.state !== "Active") text = "Resting";
  else if (!seat.tool) text = "Recruited, waiting for its interview";
  return (
    <div className="status small">
      <span className={`dot ${seat.state === "Active" && seat.tool ? "on" : ""}`} />
      {text}
    </div>
  );
}
