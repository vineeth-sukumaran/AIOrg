import { useEffect, useState } from "react";

import { CARRIERS, api, TOOL_NAMES, errorText } from "../api";
import type { Discovery, ToolId, ToolInfo } from "../api";
import { count, limitText, plural, usageText } from "../format";
import { RepositoryGuide } from "./RepositoryGuide";
import { SignInGuide } from "./SignInGuide";
import { ToolUpdate, useUpdates } from "../ToolUpdate";
import { EntranceTest } from "./EntranceTest";
import { Strongest } from "./Strongest";
import { OtherTools } from "./OtherTools";
import { Services } from "./Services";
import type { Found, StepProps } from "./SetupFlow";

/** Step 1: subscriptions, repository and workspace folder. */
export function ConnectStep({
  state,
  tools,
  found,
  discover,
  change,
  changePlan,
  detect,
  refreshTools,
}: StepProps) {
  const { updates, refresh: refreshUpdates } = useUpdates();
  const afterUpdate = async () => {
    await Promise.all([refreshTools(), refreshUpdates()]);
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
          OmniForge runs the vendor tools that are installed and signed in on this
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
              const usable = tool.installed;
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
                    {tool.installed &&
                      (updates === null ? (
                        <span className="soft small" role="status">
                          Checking whether a newer version is out
                        </span>
                      ) : (
                        updates
                          .filter((u) => u.id === tool.id)
                          .map((u) => <ToolUpdate key={u.id} update={u} onDone={afterUpdate} />)
                      ))}
                    {tool.installed && (
                      <SignedIn
                        state={found[tool.id]}
                        onCheck={() => discover(tool.id)}
                      />
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <OtherTools
        profiles={state.profiles}
        usable={state.plans
          .filter(
            (p) =>
              p.enabled &&
              p.tool !== "OpenCode" &&
              p.tool !== "Other" &&
              found[p.tool]?.result?.signed_in === true,
          )
          .map((p) => p.tool)}
        prefer={state.product_owner}
        updates={updates ?? []}
        onUpdated={refreshUpdates}
        onChange={(profiles) => change({ profiles })}
      />

      <Services
        services={state.services}
        carriers={CARRIERS.filter(
          (id) =>
            state.plans.some((p) => p.tool === id && p.enabled) &&
            (tools ?? []).some((t) => t.id === id && t.installed),
        )}
        onChange={(services) => change({ services })}
      />

      <section className="stack">
        <h2>Your product</h2>
        <RepositoryGuide
          repository={state.repository}
          onChange={(repository) => change({ repository })}
        />

        <div className="field">
          <label htmlFor="workspace">Folder on this PC</label>
          <div className="with-button">
            <input
              id="workspace"
              className="input"
              placeholder="Choose or type a folder"
              value={state.workspace ?? ""}
              onChange={(e) => change({ workspace: e.target.value })}
            />
            <button className="btn" onClick={() => void chooseFolder()}>
              Choose folder
            </button>
          </div>
          <span className="hint">
            A folder on this PC for the product's files. It is the only place
            agents may read and write.
          </span>
        </div>
      </section>
    </>
  );
}

function ToolFound({ tool }: { tool: ToolInfo }) {
  const [steps, setSteps] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  if (!tool.installed) {
    const install = async () => {
      setProblem(null);
      try {
        setSteps((await (await api()).openInstall(tool.id)).steps);
      } catch (e) {
        setProblem(errorText(e));
      }
    };
    return (
      <div className="stack tight">
        <span className="status soft small">
          <span className="dot" />
          <span>Not found on this PC.</span>
        </span>
        <div className="row">
          {tool.install_command && (
            <button className="btn" onClick={() => void install()}>
              Install {tool.name}
            </button>
          )}
          <button
            className="btn quiet"
            onClick={() => void api().then((a) => a.openExternal(tool.install_page))}
          >
            Open its install page
          </button>
        </div>
        {tool.install_command && !steps && (
          <span className="soft small">
            Install runs the maker's own command in a window you can watch:{" "}
            <code>{tool.install_command}</code>
          </span>
        )}
        {steps && <span className="small">{steps}</span>}
        {problem && (
          <span className="status bad small" role="alert">
            <span className="dot bad" />
            <span>{problem}</span>
          </span>
        )}
      </div>
    );
  }
  return (
    <span className="status small">
      <span className="dot ok" />
      <span>
        Found{tool.found_in ? `, ${tool.found_in}` : ""}
        {tool.version ? `: ${tool.version}` : ""}
      </span>
    </span>
  );
}

/** Whether an installed tool is signed in, with the way to sign in if not. */
function SignedIn(props: {
  state: Found | undefined;
  onCheck: () => void | Promise<void>;
}) {
  const result = props.state?.result;
  if (!result)
    return props.state?.asking ? (
      <span className="working small" role="status">
        <span className="dot" />
        Checking the sign-in
      </span>
    ) : null;
  if (result.signed_in === false)
    return <SignInGuide tool={result.tool} onCheck={props.onCheck} />;
  if (result.signed_in === true)
    return (
      <span className="status small">
        <span className="dot ok" />
        <span>Signed in{result.plan ? `, plan: ${result.plan}` : ""}</span>
      </span>
    );
  return null;
}

/** Step 2: what each chosen tool reports about itself. */
export function DiscoverStep({ state, probes, probe, found, discover }: StepProps) {
  const chosen = state.plans.filter((p) => p.enabled);
  const chosenTools = chosen.map((p) => p.tool).join(",");

  // Ask each chosen tool once when this step opens.
  useEffect(() => {
    for (const tool of chosenTools.split(",").filter(Boolean) as ToolId[]) {
      if (!found[tool]) void discover(tool);
    }
    // Only the list of chosen tools should start this again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chosenTools]);

  return (
    <>
      <header className="stack tight">
        <h1>See what each subscription offers</h1>
        <p className="soft">
          OmniForge asks each tool about your plan, its models and its limits.
          Asking uses none of your plan.
        </p>
      </header>

      {chosen.length === 0 ? (
        <p>Choose at least one subscription in the first step.</p>
      ) : (
        <div>
          {chosen.map((plan) => {
            const tested = probes[plan.tool];
            const result = tested?.result;
            const asked = found[plan.tool];
            return (
              <div className="choice" key={plan.tool} style={{ gridTemplateColumns: "1fr" }}>
                <div className="stack tight">
                  <div className="row spread">
                    <span className="name">{TOOL_NAMES[plan.tool]}</span>
                    <div className="row">
                      <button
                        className="btn"
                        disabled={asked?.asking}
                        onClick={() => void discover(plan.tool)}
                      >
                        Ask again
                      </button>
                      <button
                        className="btn"
                        disabled={tested?.running}
                        onClick={() => probe(plan.tool)}
                      >
                        {result ? "Test again" : "Send test message"}
                      </button>
                    </div>
                  </div>

                  {asked?.asking && !asked.result && (
                    <span className="working" role="status">
                      <span className="dot" />
                      Asking {TOOL_NAMES[plan.tool]}
                    </span>
                  )}
                  {asked?.result && (
                    <Reported found={asked.result} onCheck={() => discover(plan.tool)} />
                  )}

                  {tested?.running && (
                    <span className="working" role="status">
                      <span className="dot" />
                      Waiting for the answer to the test message. This can take
                      a minute.
                    </span>
                  )}
                  {result?.answered && (
                    <span className="status" role="status">
                      <span className="dot ok" />
                      <span>
                        Answered the test message
                        {result.model ? ` with ${result.model}` : ""}. Used{" "}
                        {usageText(result.usage)}.
                      </span>
                    </span>
                  )}
                  {result && !result.answered && (
                    <div className="stack tight" role="status">
                      <span className="status bad">
                        <span className="dot bad" />
                        <span>Did not answer the test message. {result.message}</span>
                      </span>
                    </div>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}

      <p className="later">
        A test message is optional. It runs the tool once and uses a small
        amount of your plan.
      </p>
    </>
  );
}

/** What one tool reported: sign-in, plan, limits, models. */
function Reported({
  found,
  onCheck,
}: {
  found: Discovery;
  onCheck: () => void | Promise<void>;
}) {
  if (found.problem && found.signed_in === null)
    return (
      <span className="status bad" role="status">
        <span className="dot bad" />
        <span>Could not ask the tool. {found.problem}</span>
      </span>
    );

  const facts = [
    found.plan ? `Plan: ${found.plan}.` : null,
    found.credits !== null ? `${count(found.credits)} prepaid credits.` : null,
  ].filter(Boolean);
  const standard = found.models.find((m) => m.is_default);

  return (
    <div className="stack tight">
      {found.signed_in === false ? (
        <SignInGuide tool={found.tool} onCheck={onCheck} />
      ) : (
        <span className="status" role="status">
          <span className={`dot ${found.signed_in ? "ok" : ""}`} />
          <span>
            {found.signed_in ? "Signed in." : "Sign-in not reported."}{" "}
            {facts.join(" ")}
          </span>
        </span>
      )}

      {found.limits.length > 0 && (
        <dl className="facts">
          <dt>Limits</dt>
          <dd>
            {found.limits.map((limit) => (
              <div key={limit.name}>{limitText(limit)}</div>
            ))}
          </dd>
        </dl>
      )}

      {found.models.length > 0 && (
        <dl className="facts">
          <dt>Models</dt>
          <dd>
            <details>
              <summary>
                {plural(found.models.length, "model")}
                {standard ? `, ${standard.name} by default` : ""}
              </summary>
              <ul className="models">
                {found.models.map((m) => (
                  <li key={m.id}>
                    <strong>{m.name}</strong>
                    {m.description ? ` ${m.description}` : ""}
                  </li>
                ))}
              </ul>
            </details>
          </dd>
        </dl>
      )}

      {found.not_reported.length > 0 && (
        <span className="soft small">
          {TOOL_NAMES[found.tool]} does not report: {found.not_reported.join("; ")}.
        </span>
      )}
    </div>
  );
}

/** Step 3: which tool and model hold the product owner seat. */
export function OwnerStep({
  state,
  tools,
  found,
  change,
  changePlan,
  discover,
}: StepProps) {
  const chosen = state.plans.filter((p) => p.enabled);
  const owner = state.product_owner;
  const models = owner ? (found[owner.tool]?.result?.models ?? []) : [];
  // A tool added through a profile is named with the model.
  const ownerProfile =
    owner?.tool === "Other"
      ? state.profiles.find((p) => p.id === (owner.model ?? "").split("::")[0])
      : undefined;
  const picked = models.find((m) => m.id === owner?.model);
  // Services the customer added are reached through Codex or OpenCode.
  const offered =
    owner && CARRIERS.includes(owner.tool) ? state.services.filter((s) => s.id) : [];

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
            const reported = found[plan.tool]?.result;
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
                    {reported?.signed_in === false
                      ? "Not signed in."
                      : [
                          reported?.plan ? `Plan: ${reported.plan}.` : null,
                          reported && reported.models.length > 0
                            ? `${plural(reported.models.length, "model")}.`
                            : null,
                        ]
                          .filter(Boolean)
                          .join(" ") || "Nothing reported yet."}
                  </span>
                </div>
              </label>
            );
          })}
          {state.profiles.map((p) => (
            <label className="choice" key={p.id} style={{ cursor: "pointer" }}>
              <input
                type="radio"
                name="owner-tool"
                checked={ownerProfile?.id === p.id}
                onChange={() => change({ product_owner: { tool: "Other", model: p.id } })}
              />
              <div className="stack tight">
                <span className="name">{p.name}</span>
                <span className="soft small">A tool you added.</span>
              </div>
            </label>
          ))}
        </div>
      )}

      {ownerProfile && ownerProfile.models.length > 0 && (
        <div className="field" style={{ maxWidth: 480 }}>
          <label htmlFor="owner-model">Model</label>
          <select
            id="owner-model"
            className="input"
            value={owner?.model ?? ownerProfile.id}
            onChange={(e) => change({ product_owner: { tool: "Other", model: e.target.value } })}
          >
            <option value={ownerProfile.id}>The tool's own choice</option>
            {ownerProfile.models.map((m) => (
              <option key={m} value={`${ownerProfile.id}::${m}`}>
                {m}
              </option>
            ))}
          </select>
        </div>
      )}

      {owner && owner.tool !== "Other" && (models.length > 0 || offered.length > 0) && (
        <div className="field" style={{ maxWidth: 480 }}>
          <label htmlFor="owner-model">Model</label>
          <select
            id="owner-model"
            className="input"
            value={owner.model ?? ""}
            onChange={(e) =>
              change({
                product_owner: { tool: owner.tool, model: e.target.value || null },
              })
            }
          >
            <option value="">The tool's own choice</option>
            {models.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name}
              </option>
            ))}
            {offered.map((service) => (
              <optgroup key={service.id} label={service.name}>
                {service.models.map((m) => (
                  <option key={m} value={`${service.id}::${m}`}>
                    {m}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
          <span className="hint">
            {picked?.description ??
              `These are the models ${TOOL_NAMES[owner.tool]} reports for your plan.`}
          </span>
        </div>
      )}

      {owner && owner.tool !== "Other" && models.length === 0 && offered.length === 0 && (
        <div className="field" style={{ maxWidth: 480 }}>
          <label htmlFor="owner-model">Model</label>
          <input
            id="owner-model"
            className="input"
            placeholder="Leave empty to use the tool's own choice"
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
            {TOOL_NAMES[owner.tool]} does not list its models. Type a model's
            name as its maker writes it, or leave this empty. The entrance test
            finds the name the tool accepts.
          </span>
        </div>
      )}

      {owner && (
        <EntranceTest
          key={`${owner.tool}/${owner.model ?? ""}`}
          tool={owner.tool}
          model={owner.model}
          onNamed={(model) => change({ product_owner: { tool: owner.tool, model } })}
        />
      )}
      <LeftOut
        state={state}
        tools={tools}
        found={found}
        changePlan={changePlan}
        discover={discover}
      />
      {owner && (
        <Strongest
          tool={owner.tool}
          model={owner.model}
          onChoose={(tool, model) => change({ product_owner: { tool, model } })}
        />
      )}
    </>
  );
}

/**
 * Installed tools whose models cannot be chosen or compared yet, each with
 * the one button that changes it: sign in, or use the tool.
 */
function LeftOut({
  state,
  tools,
  found,
  changePlan,
  discover,
}: Pick<StepProps, "state" | "tools" | "found" | "changePlan" | "discover">) {
  const installed = (tools ?? []).filter((t) => t.installed);
  const signedOut = installed.filter((t) => found[t.id]?.result?.signed_in === false);
  const unused = installed.filter(
    (t) =>
      found[t.id]?.result?.signed_in === true &&
      !state.plans.some((p) => p.tool === t.id && p.enabled),
  );
  if (signedOut.length === 0 && unused.length === 0) return null;

  return (
    <section className="stack" aria-label="Tools that are left out">
      {signedOut.map((t) => (
        <SignInGuide
          key={t.id}
          tool={t.id}
          onCheck={() => discover(t.id)}
          why="Its models cannot be chosen or compared until you sign in to it once."
        />
      ))}
      {unused.map((t) => (
        <div className="row spread" key={t.id}>
          <span className="small">
            {t.name} is signed in but not chosen, so its models are left out.
          </span>
          <button className="btn" onClick={() => changePlan(t.id, { enabled: true })}>
            Use {t.name}
          </button>
        </div>
      ))}
    </section>
  );
}

/** Step 4: how much of each subscription the organisation may use. */
export function ReserveStep({ state, found, changePlan }: StepProps) {
  const chosen = state.plans.filter((p) => p.enabled);

  return (
    <>
      <header className="stack tight">
        <h1>Decide how much OmniForge may use</h1>
        <p className="soft">
          The rest of each subscription stays free for your own work.
        </p>
      </header>

      {chosen.length === 0 ? (
        <p>Choose at least one subscription in the first step.</p>
      ) : (
        <div>
          {chosen.map((plan) => {
            const reported = found[plan.tool]?.result;
            return (
              <div className="choice" key={plan.tool} style={{ gridTemplateColumns: "1fr" }}>
                <div className="stack tight">
                  <span className="name">{TOOL_NAMES[plan.tool]}</span>
                  {reported && (reported.limits.length > 0 || reported.credits !== null) && (
                    <dl className="facts">
                      <dt>Now</dt>
                      <dd>
                        {reported.limits.map((limit) => (
                          <div key={limit.name}>{limitText(limit)}</div>
                        ))}
                        {reported.credits !== null && (
                          <div>{count(reported.credits)} prepaid credits</div>
                        )}
                      </dd>
                    </dl>
                  )}
                  <div className="field">
                    <label htmlFor={`share-${plan.tool}`}>
                      OmniForge may use up to{" "}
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
                </div>
              </div>
            );
          })}
        </div>
      )}

      <p className="later">
        This version saves these limits and records what each session uses.
        Holding work back at the limit is not built yet.
      </p>
    </>
  );
}
