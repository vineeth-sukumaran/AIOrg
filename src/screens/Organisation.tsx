import type { Snapshot } from "../api";
import { plural, toolAndModel } from "../format";

/** The seats that exist right now. */
export function Organisation({ snapshot }: { snapshot: Snapshot }) {
  const active = snapshot.seats.filter((s) => s.state === "Active").length;

  return (
    <div className="page">
      <header className="page-head">
        <h1>Organisation</h1>
        <p className="soft">
          {plural(snapshot.seats.length, "seat")}, {active} active. A seat is
          one role on one part of the product. It keeps its experience between
          tasks and rests when it has no work.
        </p>
      </header>

      {snapshot.seats.length === 0 ? (
        <p>No seats yet. Finish setup to appoint the product owner.</p>
      ) : (
        <table className="ledger">
          <thead>
            <tr>
              <th>Role</th>
              <th>Works on</th>
              <th>Processes</th>
              <th>Tool and model</th>
              <th>State</th>
            </tr>
          </thead>
          <tbody>
            {snapshot.seats.map((seat) => (
              <tr key={seat.id}>
                <td>
                  <strong>{seat.role_title}</strong>
                  {seat.standing && (
                    <>
                      {" "}
                      <span className="tag">Standing</span>
                    </>
                  )}
                </td>
                <td>{seat.scope}</td>
                <td>{seat.processes.join(", ")}</td>
                <td>{toolAndModel(seat.tool, seat.model)}</td>
                <td>
                  <span className="status">
                    <span className={`dot ${seat.state === "Active" ? "on" : ""}`} />
                    {seat.state === "Active" ? "Active" : "Resting"}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      <p className="later">
        You appoint the product owner. The product owner recruits feature
        owners and the system architect, and each of them recruits the seats
        below. Recruiting by interview is not built yet, so this version has
        the product owner only.
      </p>
    </div>
  );
}
