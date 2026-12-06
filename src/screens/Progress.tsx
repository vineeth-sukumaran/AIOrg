import { useState } from "react";

import { api, errorText } from "../api";
import type { Snapshot } from "../api";
import { compact, count, limitText, when } from "../format";
import { VModel } from "./VModel";

/** Live state of the organisation: the V, work packages, subscriptions. */
export function Progress(props: { snapshot: Snapshot; onChanged: () => void }) {
  const { snapshot } = props;
  const { work } = snapshot;
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  /** Asks every chosen tool again for its plan and what is left of it. */
  const askTools = async () => {
    setAsking(true);
    setError(null);
    try {
      const engine = await api();
      await Promise.all(snapshot.usage.map((u) => engine.discoverTool(u.tool)));
      props.onChanged();
    } catch (e) {
      setError(errorText(e));
    }
    setAsking(false);
  };

  const times = snapshot.usage
    .map((u) => u.discovery?.at ?? 0)
    .filter((at) => at > 0);
  const asked = times.length > 0 ? when(Math.min(...times)) : null;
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
            No work packages yet. Building from the approved plan is not part
            of this version, so these stay at zero for now.
          </p>
        )}
      </section>

      <section className="stack tight">
        <div className="row spread">
          <h2>Subscriptions</h2>
          <button className="btn" disabled={asking} onClick={() => void askTools()}>
            {asking ? "Asking the tools" : "Ask the tools again"}
          </button>
        </div>
        {snapshot.usage.length === 0 ? (
          <p className="soft">No subscription is chosen.</p>
        ) : (
          <table className="ledger">
            <thead>
              <tr>
                <th>Tool</th>
                <th>Left on your plan</th>
                <th>OmniForge may use</th>
                <th className="num">Sessions run</th>
                <th className="num">Tokens in</th>
                <th className="num">Tokens out</th>
              </tr>
            </thead>
            <tbody>
              {snapshot.usage.map((u) => {
                const reported = u.discovery;
                return (
                  <tr key={u.tool}>
                    <td>
                      <strong>{u.name}</strong>
                      {reported?.plan && <span className="soft"> {reported.plan}</span>}
                      {u.preferred && (
                        <>
                          {" "}
                          <span className="tag">Used more</span>
                        </>
                      )}
                    </td>
                    <td className="small">
                      {reported && reported.limits.length > 0 ? (
                        reported.limits.map((limit) => (
                          <div key={limit.name}>{limitText(limit)}</div>
                        ))
                      ) : (
                        <span className="soft">
                          {reported ? "Not reported by the tool" : "Not asked yet"}
                        </span>
                      )}
                      {reported && reported.credits !== null && (
                        <div>{count(reported.credits)} prepaid credits</div>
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
                );
              })}
            </tbody>
          </table>
        )}
        {error && (
          <p className="status bad" role="alert">
            <span className="dot bad" />
            <span>{error}</span>
          </p>
        )}
        <p className="later">
          What is left comes from each tool as it reports it{asked ? `, last asked ${asked}` : ""}.
          Sessions and tokens are what OmniForge itself ran. Where a tool does not
          report what is left, OmniForge will measure it from use, which is not
          built yet.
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
