import { useState } from "react";

import { api, errorText, TOOL_NAMES } from "../api";
import type { RepositoryCheck, ToolInfo } from "../api";
import { usageText } from "../format";
import type { StepProps } from "./SetupFlow";

function signInHint(tool: ToolInfo | undefined): string {
  const command = tool?.command ?? "the tool";
  return `Open a terminal, run ${command}, sign in, then test again.`;
}

/** Step 1: subscriptions, repository and workspace folder. */
export function ConnectStep({ state, tools, change, changePlan, detect }: StepProps) {
  const [check, setCheck] = useState<RepositoryCheck | null>(null);
  const [checking, setChecking] = useState(false);

  const checkRepository = async () => {
    setChecking(true);
    setCheck(null);
    try {
      setCheck(await (await api()).checkRepository(state.repository ?? ""));
    } catch (e) {
      setCheck({ reachable: false, message: errorText(e) });
    }
    setChecking(false);
  };

  const chooseFolder = async () => {
    const picked = await (await api()).pickFolder();
    if (picked) change({ workspace: picked });
  };

  return (
    <>
      <header className="stack tight">
        <h1>Connect your subscriptions and your product</h1>
        <p className="soft">
          AIOrg runs the vendor tools that are installed and signed in on this
          PC. It never sees or stores your logins.
        </p>
      </header>

      <section className="stack tight">
        <div className="row spread">
          <h2>AI subscriptions</h2>
          <button className="btn" onClick={detect} disabled={tools === null}>
            Look again
          </button>
        </div>
        {tools === null ? (
          <p className="soft" role="status">
            Looking for tools on this PC
          </p>
        ) : (
          <div>
            {tools.map((tool) => {
              const plan = state.plans.find((p) => p.tool === tool.id);
              const usable = tool.installed && tool.has_connector;
              const enabled = usable && !!plan?.enabled;
              return (
                <div className={`choice ${usable ? "" : "off"}`} key={tool.id}>
                  <input
                    type="checkbox"
                    id={`use-${tool.id}`}
                    checked={enabled}
                    disabled={!usable}
                    onChange={(e) =>
                      changePlan(tool.id, { enabled: e.target.checked })
                    }
                  />
                  <div className="stack tight">
                    <label htmlFor={`use-${tool.id}`}>
                      <span className="name">{tool.name}</span>{" "}
                      <span className="soft">by {tool.vendor}</span>
                    </label>
                    <ToolFound tool={tool} />
                    {enabled && plan && (
                      <div className="inline-fields">
                        <div className="field">
                          <label htmlFor={`plan-${tool.id}`}>Your plan</label>
                          <input
                            id={`plan-${tool.id}`}
                            className="input"
                            placeholder="For example Max or Pro"
                            value={plan.plan_name}
                            onChange={(e) =>
                              changePlan(tool.id, { plan_name: e.target.value })
                            }
                          />
                        </div>
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section className="stack">
        <h2>Your product</h2>
        <div className="field">
          <label htmlFor="repository">GitHub repository</label>
          <div className="with-button">
            <input
              id="repository"
              className="input"
              placeholder="https://github.com/owner/name"
              value={state.repository ?? ""}
              onChange={(e) => {
                change({ repository: e.target.value });
                setCheck(null);
              }}
            />
            <button
              className="btn"
              disabled={checking || !state.repository?.trim()}
              onClick={() => void checkRepository()}
            >
              {checking ? "Checking" : "Check access"}
            </button>
          </div>
          <span className="hint">
            Everything the agents produce is kept here. Git on this PC must
            already be signed in to GitHub.
          </span>
          {check && (
            <span className={`status ${check.reachable ? "" : "bad"}`} role="status">
              <span className={`dot ${check.reachable ? "ok" : "bad"}`} />
              {check.message}
            </span>
          )}
        </div>

        <div className="field">
          <label htmlFor="workspace">Workspace folder</label>
          <div className="with-button">
            <input
              id="workspace"
              className="input"
              placeholder="A folder on this PC"
              value={state.workspace ?? ""}
              onChange={(e) => change({ workspace: e.target.value })}
            />
            <button className="btn" onClick={() => void chooseFolder()}>
              Choose folder
            </button>
          </div>
          <span className="hint">
            The one folder where agents may read and write files.
          </span>
        </div>
      </section>
    </>
  );
}

function ToolFound({ tool }: { tool: ToolInfo }) {
  if (!tool.installed)
    return (
      <span className="status soft small">
        <span className="dot" />
        Not found on this PC. Install it, sign in, then look again.
      </span>
    );
  if (!tool.has_connector)
    return (
      <span className="status soft small">
        <span className="dot" />
        Found{tool.version ? `, ${tool.version}` : ""}. This version of AIOrg
        cannot run it yet.
      </span>
    );
  return (
    <span className="status small">
      <span className="dot ok" />
      Found{tool.version ? `, ${tool.version}` : ""}
    </span>
  );
}

/** Step 2: confirm each chosen tool answers with the customer's sign-in. */
export function DiscoverStep({ state, tools, probes, probe }: StepProps) {
  const chosen = state.plans.filter((p) => p.enabled);

  return (
    <>
      <header className="stack tight">
        <h1>Check that each tool answers</h1>
        <p className="soft">
          AIOrg sends one short message through each tool, using your own
          sign-in. Each test uses a small amount of your subscription.
        </p>
      </header>

      {chosen.length === 0 ? (
        <p>Choose at least one subscription in the first step.</p>
      ) : (
        <div>
          {chosen.map((plan) => {
            const info = tools?.find((t) => t.id === plan.tool);
            const state = probes[plan.tool];
            const result = state?.result;
            return (
              <div className="choice" key={plan.tool} style={{ gridTemplateColumns: "1fr" }}>
                <div className="row spread">
                  <div className="stack tight grow">
                    <span className="name">{TOOL_NAMES[plan.tool]}</span>
                    {state?.running && (
                      <span className="working" role="status">
                        <span className="dot" />
                        Waiting for the answer. This can take a minute.
                      </span>
                    )}
                    {result?.answered && (
                      <span className="status" role="status">
                        <span className="dot ok" />
                        <span>
                          Answered
                          {result.model ? ` with ${result.model}` : ""}. Used{" "}
                          {usageText(result.usage)}.
                        </span>
                      </span>
                    )}
                    {result && !result.answered && (
                      <div className="stack tight" role="status">
                        <span className="status bad">
                          <span className="dot bad" />
                          <span>Did not answer. {result.message}</span>
                        </span>
                        <span className="soft small">{signInHint(info)}</span>
                      </div>
                    )}
                    {!state && (
                      <span className="soft small">Not tested yet</span>
                    )}
                  </div>
                  <button
                    className="btn"
                    disabled={state?.running}
                    onClick={() => probe(plan.tool)}
                  >
                    {result ? "Test again" : "Send test message"}
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <p className="later">
        This version confirms the sign-in and shows which model answers by
        default. Finding each plan's full list of models and its limits
        automatically is not built yet.
      </p>
    </>
  );
}

/** Step 3: which tool and model hold the product owner seat. */
export function OwnerStep({ state, probes, change }: StepProps) {
  const chosen = state.plans.filter((p) => p.enabled);
  const owner = state.product_owner;

  return (
    <>
      <header className="stack tight">
        <h1>Choose your product owner</h1>
        <p className="soft">
          The product owner is the one agent you talk to. It plans the product
          and recruits every other agent, so give it the strongest model you
          have.
        </p>
      </header>

      {chosen.length === 0 ? (
        <p>Choose at least one subscription in the first step.</p>
      ) : (
        <div role="radiogroup" aria-label="Tool for the product owner">
          {chosen.map((plan) => {
            const answered = probes[plan.tool]?.result;
            return (
              <label className="choice" key={plan.tool} style={{ cursor: "pointer" }}>
                <input
                  type="radio"
                  name="owner-tool"
                  checked={owner?.tool === plan.tool}
                  onChange={() =>
                    change({ product_owner: { tool: plan.tool, model: null } })
                  }
                />
                <div className="stack tight">
                  <span className="name">{TOOL_NAMES[plan.tool]}</span>
                  <span className="soft small">
                    {plan.plan_name ? `${plan.plan_name} plan. ` : ""}
                    {answered?.answered && answered.model
                      ? `Answers with ${answered.model} by default.`
                      : answered?.answered
                        ? "Answered the test. The tool did not report its model."
                        : "Not tested yet."}
                  </span>
                </div>
              </label>
            );
          })}
        </div>
      )}

      {owner && (
        <div className="field" style={{ maxWidth: 420 }}>
          <label htmlFor="owner-model">Model</label>
          <input
            id="owner-model"
            className="input"
            placeholder="Leave empty to use the tool's default"
            value={owner.model ?? ""}
            onChange={(e) =>
              change({
                product_owner: {
                  tool: owner.tool,
                  model: e.target.value.trim() ? e.target.value : null,
                },
              })
            }
          />
          <span className="hint">
            Use the name {TOOL_NAMES[owner.tool]} itself accepts for its model
            option. Test the tool again after changing this.
          </span>
        </div>
      )}

      <p className="later">
        AIOrg does not yet compare your subscriptions to recommend the
        strongest model. For now the choice is yours.
      </p>
    </>
  );
}

/** Step 4: how much of each subscription the organisation may use. */
export function ReserveStep({ state, changePlan }: StepProps) {
  const chosen = state.plans.filter((p) => p.enabled);

  return (
    <>
      <header className="stack tight">
        <h1>Decide how much AIOrg may use</h1>
        <p className="soft">
          The rest of each subscription stays free for your own work.
        </p>
      </header>

      {chosen.length === 0 ? (
        <p>Choose at least one subscription in the first step.</p>
      ) : (
        <div>
          {chosen.map((plan) => (
            <div className="choice" key={plan.tool} style={{ gridTemplateColumns: "1fr" }}>
              <div className="stack tight">
                <span className="name">{TOOL_NAMES[plan.tool]}</span>
                <div className="field">
                  <label htmlFor={`share-${plan.tool}`}>
                    AIOrg may use up to{" "}
                    <span className="figure">{plan.share_percent}%</span>
                  </label>
                  <input
                    id={`share-${plan.tool}`}
                    type="range"
                    min={10}
                    max={100}
                    step={5}
                    value={plan.share_percent}
                    onChange={(e) =>
                      changePlan(plan.tool, {
                        share_percent: Number(e.target.value),
                      })
                    }
                  />
                </div>
                <div className="inline-fields">
                  <label className="row" style={{ flexWrap: "nowrap" }}>
                    <input
                      type="checkbox"
                      checked={plan.preferred}
                      onChange={(e) =>
                        changePlan(plan.tool, { preferred: e.target.checked })
                      }
                    />
                    <span>Use this one more than the others</span>
                  </label>
                  <div className="field">
                    <label htmlFor={`credits-${plan.tool}`}>
                      Prepaid credits to use
                    </label>
                    <input
                      id={`credits-${plan.tool}`}
                      className="input"
                      type="number"
                      min={0}
                      placeholder="None"
                      value={plan.credits ?? ""}
                      onChange={(e) =>
                        changePlan(plan.tool, {
                          credits:
                            e.target.value === ""
                              ? null
                              : Math.max(0, Math.floor(Number(e.target.value))),
                        })
                      }
                    />
                  </div>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}

      <p className="later">
        This version saves these limits and records what each session uses.
        Holding work back at the limit starts once AIOrg can measure what your
        plan allows, which is not built yet.
      </p>
    </>
  );
}
