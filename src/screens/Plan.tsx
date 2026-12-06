import { useCallback, useEffect, useRef, useState } from "react";

import { Line } from "../Answer";
import { api, errorText } from "../api";
import type { Part, Plan as PlanData, ProductOwnerChoice, Snapshot } from "../api";
import { repoName, when } from "../format";
import { SignInGuide } from "../setup/SignInGuide";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

const PARTS: { part: Part; title: string; approve: string }[] = [
  {
    part: "Examples",
    title: "Features and acceptance examples",
    approve: "Approve the examples",
  },
  { part: "Rollout", title: "Rollout order", approve: "Approve the rollout order" },
  {
    part: "Rules",
    title: "Rules and industry",
    approve: "Approve the rules and industry",
  },
];

/**
 * The plan the product owner drafts from the conversation. The customer
 * approves its three parts; the approved plan is saved to the repository.
 */
export function Plan(props: {
  owner: ProductOwnerChoice | null;
  snapshot: Snapshot | null;
  onChanged: () => void;
}) {
  /** `undefined` while loading, `null` when no plan has been drafted. */
  const [plan, setPlan] = useState<PlanData | null | undefined>(undefined);
  const [busy, setBusy] = useState<"draft" | "approve" | "save" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [signedOut, setSignedOut] = useState(false);
  const [changes, setChanges] = useState("");

  const load = useCallback(async () => {
    try {
      setPlan(await (await api()).plan());
    } catch (e) {
      setPlan(null);
      setError(sentence(errorText(e)));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  // What the product owner is doing right now, also when the draft was
  // started before this screen was opened.
  const ownerWork =
    props.snapshot?.seats.find((s) => s.role === "ProductOwner")?.working_on ?? null;
  const drafting = busy === "draft" || (ownerWork !== null && /plan/i.test(ownerWork));
  const wasDrafting = useRef(false);
  useEffect(() => {
    if (wasDrafting.current && !drafting) void load();
    wasDrafting.current = drafting;
  }, [drafting, load]);

  const checkSignIn = async () => {
    if (!props.owner) return;
    try {
      const reported = await (await api()).discoverTool(props.owner.tool);
      setSignedOut(reported.signed_in === false);
    } catch {
      setSignedOut(false);
    }
  };

  const run = async (
    what: "draft" | "approve" | "save",
    action: () => Promise<PlanData>,
  ) => {
    if (busy !== null) return false;
    setBusy(what);
    setError(null);
    let ok = true;
    try {
      setPlan(await action());
      props.onChanged();
    } catch (e) {
      ok = false;
      setError(sentence(errorText(e)));
      if (what === "draft") void checkSignIn();
    }
    setBusy(null);
    return ok;
  };

  const draft = async (asked: string | null) => {
    const done = await run("draft", async () => (await api()).planDraft(asked));
    if (done && asked) setChanges("");
  };

  const approvedCount = plan ? PARTS.filter((p) => plan.approved[p.part]).length : 0;

  return (
    <div className="page">
      <header className="page-head">
        <h1>Plan</h1>
        {plan ? (
          <p className="soft">
            Version {plan.version}, drafted {when(plan.drafted_at)} by{" "}
            {plan.drafted_by}. {approvedCount} of 3 parts approved.
          </p>
        ) : (
          <p className="soft">
            The product owner turns your conversation into features, examples
            you can check, the order to build in, and rules. You approve each
            part before anything is built from it.
          </p>
        )}
      </header>

      {error && (
        <p className="status bad" role="alert">
          <span className="dot bad" />
          <span>{error}</span>
        </p>
      )}
      {signedOut && props.owner && (
        <SignInGuide tool={props.owner.tool} onCheck={() => void checkSignIn()} />
      )}

      {drafting && (
        <div className="working" role="status">
          <span className="dot" />
          The product owner is {plan ? "redrafting" : "drafting"} the plan. This
          can take a few minutes.
        </div>
      )}

      {plan === null && !drafting && (
        <div className="stack">
          <h2>No plan yet</h2>
          <p>
            Tell the product owner what you want to build first. When the goals
            are clear, have it draft the plan here.
          </p>
          <div>
            <button className="btn primary" onClick={() => void draft(null)}>
              Draft the plan
            </button>
          </div>
        </div>
      )}

      {plan && (
        <>
          <p>
            <Line text={plan.summary} />
          </p>

          {plan.open_questions.length > 0 && (
            <section className="stack tight">
              <h2>Open questions</h2>
              <ul className="plain">
                {plan.open_questions.map((q, i) => (
                  <li key={i}>
                    <Line text={q} />
                  </li>
                ))}
              </ul>
              <p className="soft small">
                Answer these in the conversation, then ask for a new draft
                below.
              </p>
            </section>
          )}

          {PARTS.map(({ part, title, approve }) => {
            const at = plan.approved[part];
            return (
              <section className="part" key={part} aria-label={title}>
                <div className="part-head">
                  <h2>{title}</h2>
                  {at ? (
                    <span className="status">
                      <span className="dot ok" />
                      Approved {when(at)}
                    </span>
                  ) : (
                    <button
                      className="btn primary"
                      disabled={busy !== null || drafting}
                      onClick={() =>
                        void run("approve", async () => (await api()).planApprove(part))
                      }
                    >
                      {approve}
                    </button>
                  )}
                </div>
                {part === "Examples" && <Features plan={plan} />}
                {part === "Rollout" && <Rollout plan={plan} />}
                {part === "Rules" && <Rules plan={plan} />}
              </section>
            );
          })}

          <SavedStatus
            plan={plan}
            repository={props.snapshot?.repository ?? null}
            busy={busy !== null}
            onSave={() => void run("save", async () => (await api()).planSave())}
          />

          <form
            className="stack tight"
            onSubmit={(e) => {
              e.preventDefault();
              if (changes.trim()) void draft(changes.trim());
            }}
          >
            <h2>Ask for changes</h2>
            <label className="label" htmlFor="plan-changes">
              What should be different
            </label>
            <textarea
              id="plan-changes"
              className="input"
              value={changes}
              placeholder="For example: leave out due dates for now, and build the list before search"
              onChange={(e) => setChanges(e.target.value)}
            />
            <div className="row spread">
              <span className="soft small">
                A new draft has a new version number and needs your approval
                again.
              </span>
              <button
                className="btn"
                type="submit"
                disabled={busy !== null || drafting || !changes.trim()}
              >
                Redraft the plan
              </button>
            </div>
          </form>
        </>
      )}

      <p className="later">
        This version stops at the approved plan and the first recruited seats.
        Interviews, and agents that design, write and test the product, are not
        built yet.
      </p>
    </div>
  );
}

function Features({ plan }: { plan: PlanData }) {
  return (
    <div className="stack">
      {plan.features.map((feature) => (
        <article className="feature" key={feature.id}>
          <h3>
            <span className="ref">{feature.id}</span> {feature.name}
          </h3>
          <p>
            <Line text={feature.description} />
          </p>
          <dl className="examples">
            {feature.examples.map((example) => (
              <div key={example.id}>
                <dt className="ref">{example.id}</dt>
                <dd>
                  <Line text={example.text} />
                </dd>
              </div>
            ))}
          </dl>
        </article>
      ))}
    </div>
  );
}

function Rollout({ plan }: { plan: PlanData }) {
  const name = (id: string) => plan.features.find((f) => f.id === id)?.name ?? "";
  return (
    <div className="stack tight">
      <ol className="stages">
        {plan.rollout.map((stage, i) => (
          <li key={i}>
            <span className="stage-name">Stage {i + 1}</span>
            <ul className="plain">
              {stage.features.map((id) => (
                <li key={id}>
                  <span className="ref">{id}</span> {name(id)}
                </li>
              ))}
            </ul>
          </li>
        ))}
      </ol>
      <p className="soft small">
        Stages are built one after the other. Features in the same stage are
        built at the same time.
      </p>
    </div>
  );
}

function Rules({ plan }: { plan: PlanData }) {
  const industry = plan.industry;
  return (
    <div className="stack">
      {plan.rules.length > 0 ? (
        <ul className="plain">
          {plan.rules.map((rule, i) => (
            <li key={i}>
              <Line text={rule} />
            </li>
          ))}
        </ul>
      ) : (
        <p className="soft">The product owner proposed no rules.</p>
      )}

      <div className="stack tight">
        <h3>Industry: {industry.name}</h3>
        {industry.why && (
          <p>
            <Line text={industry.why} />
          </p>
        )}
        <dl className="facts wide">
          {industry.standards.length > 0 && (
            <>
              <dt>Standards that may apply</dt>
              <dd>{industry.standards.join(", ")}</dd>
            </>
          )}
          {industry.rigour && (
            <>
              <dt>How careful the work must be</dt>
              <dd>
                <Line text={industry.rigour} />
              </dd>
            </>
          )}
          {industry.extra_roles.length > 0 && (
            <>
              <dt>Extra roles</dt>
              <dd>
                <ul className="plain">
                  {industry.extra_roles.map((role, i) => (
                    <li key={i}>
                      <strong>{role.title}</strong>
                      {role.why && `: ${role.why}`}
                    </li>
                  ))}
                </ul>
              </dd>
            </>
          )}
          {industry.extra_evidence.length > 0 && (
            <>
              <dt>Extra records</dt>
              <dd>
                <ul className="plain">
                  {industry.extra_evidence.map((record, i) => (
                    <li key={i}>{record}</li>
                  ))}
                </ul>
              </dd>
            </>
          )}
        </dl>
        <p className="later">
          The industry and what it adds are the product owner's proposal, not
          advice from an expert. Check every standard it names yourself. This
          version writes the proposal into the records; it does not recruit the
          extra roles or produce the extra records yet.
        </p>
      </div>
    </div>
  );
}

function SavedStatus(props: {
  plan: PlanData;
  repository: string | null;
  busy: boolean;
  onSave: () => void;
}) {
  const saved = props.plan.saved;
  const approved = PARTS.every((p) => props.plan.approved[p.part]);
  if (!approved) {
    return (
      <p className="soft">
        When all three parts are approved, the plan is saved to your repository
        {props.repository && <> ({repoName(props.repository)})</>}, in the folder{" "}
        <code>product</code>, with its ids, this conversation and a record of
        your approvals.
      </p>
    );
  }
  if (saved?.on_github) {
    return (
      <p className="status" role="status">
        <span className="dot ok" />
        <span>
          Saved to your repository as commit <code>{saved.commit}</code>, in the
          folder <code>product</code>.
        </span>
      </p>
    );
  }
  return (
    <div className="stack tight" role="status">
      <p className="status bad">
        <span className="dot bad" />
        <span>
          {saved?.commit ? (
            <>
              Saved on this PC as commit <code>{saved.commit}</code>, but not sent
              to GitHub.
            </>
          ) : (
            "The approved plan is not saved yet."
          )}{" "}
          {saved?.problem && sentence(saved.problem)}
        </span>
      </p>
      <div>
        <button className="btn" disabled={props.busy} onClick={props.onSave}>
          {saved?.commit ? "Send it to GitHub again" : "Save the plan again"}
        </button>
      </div>
    </div>
  );
}
