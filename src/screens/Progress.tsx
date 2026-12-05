import type { Snapshot } from "../api";
import { compact } from "../format";
import { VModel } from "./VModel";

/** Live state of the organisation: the V, work packages, subscriptions. */
export function Progress({ snapshot }: { snapshot: Snapshot }) {
  const { work } = snapshot;
  const anyWork =
    work.queued + work.running + work.verifying + work.merged + work.failed > 0;

  return (
    <div className="page">
      <header className="page-head">
        <h1>Progress</h1>
        <p className="soft">
          Every level on the left is checked by the level opposite it on the
          right.
        </p>
      </header>

      <VModel processes={snapshot.processes} />

      <section className="stack tight">
        <h2>Work packages</h2>
        <div className="counts">
          <Count name="Queued" value={work.queued} />
          <Count name="Running" value={work.running} />
          <Count name="Being verified" value={work.verifying} />
          <Count name="Merged" value={work.merged} />
          <Count name="Failed" value={work.failed} />
        </div>
        {!anyWork && (
          <p className="later">
            No work packages yet. Agreeing the plan and building from it are
            not part of this version, so these stay at zero for now.
          </p>
        )}
      </section>

      <section className="stack tight">
        <h2>Subscriptions</h2>
        {snapshot.usage.length === 0 ? (
          <p className="soft">No subscription is chosen.</p>
        ) : (
          <table className="ledger">
            <thead>
              <tr>
                <th>Tool</th>
                <th>AIOrg may use</th>
                <th className="num">Sessions run</th>
                <th className="num">Tokens in</th>
                <th className="num">Tokens out</th>
              </tr>
            </thead>
            <tbody>
              {snapshot.usage.map((u) => (
                <tr key={u.tool}>
                  <td>
                    <strong>{u.name}</strong>
                    {u.plan_name && <span className="soft"> {u.plan_name}</span>}
                    {u.preferred && (
                      <>
                        {" "}
                        <span className="tag">Used more</span>
                      </>
                    )}
                  </td>
                  <td>
                    <div className="row" style={{ flexWrap: "nowrap" }}>
                      <span className="figure">{u.share_percent}%</span>
                      <div className="share grow" aria-hidden="true">
                        <span style={{ width: `${u.share_percent}%` }} />
                      </div>
                    </div>
                  </td>
                  <td className="num">{u.sessions}</td>
                  <td className="num">{compact(u.usage.input_tokens)}</td>
                  <td className="num">{compact(u.usage.output_tokens)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="later">
          These are the sessions AIOrg itself ran, as each tool reported them.
          How much of each plan is left is not measured yet.
        </p>
      </section>
    </div>
  );
}

function Count({ name, value }: { name: string; value: number }) {
  return (
    <div>
      <div className="figure">{value}</div>
      <div className="small soft">{name}</div>
    </div>
  );
}
