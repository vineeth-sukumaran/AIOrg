import { useEffect, useState } from "react";

import { api, errorText, TOOL_NAMES } from "../api";
import type { Comparison, ToolId } from "../api";
import { modelText, usageText, when } from "../format";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/**
 * The search for the strongest model. The model chosen above searches the
 * web for each maker's strongest model, each one found takes the entrance
 * test, and those that pass answer one task that is marked with the names
 * hidden.
 */
export function Strongest(props: {
  tool: ToolId;
  model: string | null;
  onChoose: (tool: ToolId, model: string) => void;
}) {
  const [result, setResult] = useState<Comparison | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void api()
      .then((a) => a.strongest())
      .then(setResult)
      .catch(() => setResult(null));
  }, []);

  const run = async () => {
    setRunning(true);
    setError(null);
    try {
      setResult(await (await api()).findStrongest(props.tool, props.model));
    } catch (e) {
      setError(sentence(errorText(e)) + ".");
    }
    setRunning(false);
  };

  const starter = props.model
    ? modelText(props.model)
    : `${TOOL_NAMES[props.tool]}'s own choice of model`;

  return (
    <section className="stack tight" aria-label="Strongest model">
      <h2>Find the strongest model</h2>
      <p className="soft">
        The model chosen above searches the web for each maker's strongest
        model among those your tools offer. Each one found takes the entrance
        test. If more than one passes, they answer the same task, and the
        answers are marked without the marker knowing whose they are.
      </p>

      {running && (
        <div className="working" role="status">
          <span className="dot" />
          {sentence(starter)} is searching and comparing. This runs several
          sessions on your subscriptions and can take many minutes.
        </div>
      )}
      {error && (
        <p className="status bad" role="alert">
          <span className="dot bad" />
          <span>{error}</span>
        </p>
      )}

      {result && !running && (
        <div className="stack tight">
          <p className="soft small">
            Searched {when(result.at)} by {modelText(result.searched_by)}.
            {result.guide.length > 0 &&
              ` The task was marked on ${result.guide.length} points.`}
          </p>
          <ul className="contenders">
            {result.contenders.map((c, i) => {
              const proposed = result.proposed === i;
              return (
                <li key={`${c.tool}-${c.model}`} className={proposed ? "proposed" : ""}>
                  <div className="row spread">
                    <span>
                      <strong>{c.name}</strong> through {TOOL_NAMES[c.tool]}
                      {proposed && (
                        <>
                          {" "}
                          <span className="tag">Proposed</span>
                        </>
                      )}
                    </span>
                    <button
                      className={`btn ${proposed ? "primary" : ""}`}
                      disabled={!c.passed_test}
                      onClick={() => props.onChoose(c.tool, c.model)}
                    >
                      Use this model
                    </button>
                  </div>
                  <span className="small">
                    {c.why}{" "}
                    {c.source && (
                      <button
                        className="btn quiet inline"
                        onClick={() => void api().then((a) => a.openExternal(c.source ?? ""))}
                      >
                        Open the page it read
                      </button>
                    )}
                  </span>
                  <span className="small">
                    {c.passed_test ? "Passed the entrance test." : "Did not pass the entrance test."}
                    {c.points !== null && ` ${c.points} of ${result.guide.length} points in the comparison.`}
                    {c.note && ` ${c.note}`}
                    {c.seconds !== null && ` Answered in ${Math.round(c.seconds)} seconds`}
                    {c.usage && `, using ${usageText(c.usage)}.`}
                  </span>
                  {c.problem && <span className="small status bad">{sentence(c.problem)}</span>}
                </li>
              );
            })}
          </ul>
          {result.missing.length > 0 && (
            <div className="stack tight">
              <span className="status">
                <span className="dot busy" />
                <span>Could not take part, because none of your tools offers it:</span>
              </span>
              <ul className="plain small">
                {result.missing.map((m) => (
                  <li key={`${m.maker}-${m.model}`}>
                    <strong>{m.model}</strong>
                    {m.maker && ` (${m.maker})`}
                    {m.why && `: ${m.why}`}
                  </li>
                ))}
              </ul>
            </div>
          )}
          {result.task && (
            <details className="small">
              <summary>The task and how it was marked</summary>
              <p>{result.task}</p>
              <ol className="plain">
                {result.guide.map((point, i) => (
                  <li key={i}>{point}</li>
                ))}
              </ol>
            </details>
          )}
        </div>
      )}

      <div>
        <button className="btn" disabled={running} onClick={() => void run()}>
          {result ? "Search and compare again" : "Search and compare"}
        </button>
      </div>

      <p className="later">
        One task and one marker are a small sample, so treat the result as a
        proposal. It can only choose among models your tools offer, and it
        does not yet take cost into account.
      </p>
    </section>
  );
}
