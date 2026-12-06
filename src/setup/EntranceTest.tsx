import { useEffect, useRef, useState } from "react";

import { api, errorText, TOOL_NAMES } from "../api";
import type { TestResult, ToolId } from "../api";
import { modelText, toolAndModel, usageText } from "../format";
import { WATCH_EVERY_MS, WATCH_FOR_MS } from "./SignInGuide";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/**
 * The entrance test for the model chosen as product owner. OmniForge sets the
 * tasks and scores the answer itself; setup cannot finish without a pass.
 */
export function EntranceTest(props: {
  tool: ToolId;
  model: string | null;
  /**
   * The tool accepted the model under another name than the one typed;
   * that name is the one to keep.
   */
  onNamed: (model: string) => void;
}) {
  const [results, setResults] = useState<TestResult[]>([]);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** What to do in the update window, once it was opened. */
  const [updating, setUpdating] = useState<string | null>(null);
  /** The tool's version when its update was started; null while not watching. */
  const [versionBefore, setVersionBefore] = useState<string | null>(null);

  useEffect(() => {
    void api()
      .then((a) => a.entranceResults())
      .then(setResults)
      .catch(() => setResults([]));
  }, []);

  const result = results.find((r) => r.tool === props.tool && r.model === props.model);
  const name =
    props.tool === "Other"
      ? toolAndModel(props.tool, props.model)
      : props.model
        ? modelText(props.model)
        : `${TOOL_NAMES[props.tool]}'s own choice of model`;

  const run = async () => {
    setRunning(true);
    setError(null);
    try {
      const a = await api();
      const tested = await a.entranceTest(props.tool, props.model);
      setResults(await a.entranceResults());
      if (tested.model && tested.model !== props.model) props.onNamed(tested.model);
    } catch (e) {
      setError(sentence(errorText(e)));
    }
    setRunning(false);
  };

  /** Opens the tool's own update, then tests again once its version changed. */
  const update = async () => {
    setError(null);
    try {
      const a = await api();
      const before = (await a.detectTools()).find((t) => t.id === props.tool)?.version ?? "";
      setUpdating((await a.openUpdate(props.tool)).steps);
      setVersionBefore(before);
    } catch (e) {
      setError(sentence(errorText(e)));
    }
  };

  const testAgain = useRef(run);
  testAgain.current = run;
  useEffect(() => {
    if (versionBefore === null) return;
    let stopped = false;
    const started = Date.now();
    const timer = setInterval(() => {
      if (Date.now() - started > WATCH_FOR_MS) {
        setVersionBefore(null);
        return;
      }
      void api()
        .then((a) => a.detectTools())
        .then((tools) => {
          const now = tools.find((t) => t.id === props.tool)?.version ?? "";
          if (stopped || !now || now === versionBefore) return;
          setVersionBefore(null);
          setUpdating(null);
          void testAgain.current();
        })
        .catch(() => undefined);
    }, WATCH_EVERY_MS);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, [versionBefore, props.tool]);

  const missed = result?.checks.filter((c) => !c.passed) ?? [];

  return (
    <section className="stack tight" aria-label="Entrance test">
      <h2>Entrance test</h2>
      <p className="soft">
        Before a model becomes your product owner, OmniForge gives it a short test
        and checks the answers itself. It does not go by the model's name or by
        what the model says about itself.
      </p>

      {running ? (
        <div className="working" role="status">
          <span className="dot" />
          Testing {name}. This runs one session and can take a few minutes.
        </div>
      ) : result ? (
        <div className="stack tight" role="status">
          <span className={`status ${result.passed ? "" : "bad"}`}>
            <span className={`dot ${result.passed ? "ok" : "bad"}`} />
            <span>
              {result.problem
                ? `${name} gave no answer to check. ${sentence(result.problem)}${
                    /[.!?]$/.test(result.problem) ? "" : "."
                  }`
                : `${name} ${result.passed ? "passed" : "did not pass"}: ${
                    result.checks.length - missed.length
                  } of ${result.checks.length} checks, in ${Math.round(result.seconds)} seconds, using ${usageText(result.usage)}.`}
            </span>
          </span>
          {result.checks.length > 0 && (
            <details className="small">
              <summary>What was checked</summary>
              <ul className="checks">
                {result.checks.map((c) => (
                  <li key={c.name}>
                    <span className={`dot ${c.passed ? "ok" : "bad"}`} />
                    {c.name}
                    {!c.passed && " (missed)"}
                  </li>
                ))}
              </ul>
            </details>
          )}
          {result.needs_update ? (
            <div className="stack tight">
              <div className="row">
                <button
                  className={updating ? "btn" : "btn primary"}
                  onClick={() => void update()}
                >
                  {updating
                    ? `Open the update for ${TOOL_NAMES[props.tool]} again`
                    : `Update ${TOOL_NAMES[props.tool]}`}
                </button>
              </div>
              {versionBefore !== null && (
                <span className="working small">
                  <span className="dot" />
                  Waiting for the update. OmniForge tests the model again by
                  itself when it is done.
                </span>
              )}
              {updating ? (
                <span className="small">{updating}</span>
              ) : (
                <span className="soft small">
                  This runs {TOOL_NAMES[props.tool]}'s own update in a window
                  you can watch.
                </span>
              )}
            </div>
          ) : (
            !result.passed && <p>Choose another model above, or test this one again.</p>
          )}
        </div>
      ) : (
        <p>{sentence(name)} has not taken the test yet.</p>
      )}

      {error && (
        <p className="status bad" role="alert">
          <span className="dot bad" />
          <span>{error}</span>
        </p>
      )}

      <div>
        <button
          className={result?.needs_update ? "btn" : "btn primary"}
          disabled={running}
          onClick={() => void run()}
        >
          {result ? "Test again" : "Test this model"}
        </button>
      </div>

      <p className="later">
        This test turns away models that cannot follow a strict form, reason
        about small problems or keep to what was asked. It does not yet rank
        strong models against each other, so among those that pass the choice
        is yours.
      </p>
    </section>
  );
}
