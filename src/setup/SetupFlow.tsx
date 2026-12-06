import { useCallback, useEffect, useRef, useState } from "react";

import { api, errorText } from "../api";
import type {
  Discovery,
  PlanSetup,
  ProbeResult,
  SetupState,
  SetupView,
  ToolId,
  ToolInfo,
} from "../api";
import { Mark } from "../Mark";
import { ConnectStep, DiscoverStep, OwnerStep, ReserveStep } from "./steps";
import { SignInGuide } from "./SignInGuide";

export interface Probe {
  running: boolean;
  result: ProbeResult | null;
}

/** What a tool reported about itself, or that it is being asked now. */
export interface Found {
  asking: boolean;
  result: Discovery | null;
}

/** What every setup step receives. */
export interface StepProps {
  state: SetupState;
  tools: ToolInfo[] | null;
  probes: Partial<Record<ToolId, Probe>>;
  found: Partial<Record<ToolId, Found>>;
  /** Asks a tool about its plan, models and limits. */
  /** Asks a tool about itself again; done when it has answered. */
  discover: (tool: ToolId) => Promise<void>;
  change: (patch: Partial<SetupState>) => void;
  changePlan: (tool: ToolId, patch: Partial<PlanSetup>) => void;
  detect: () => void;
  /** Looks at the tools again without clearing what is shown. */
  refreshTools: () => Promise<void>;
  probe: (tool: ToolId) => void;
}

const STEPS = [
  { name: "Connect", view: ConnectStep },
  { name: "Discover", view: DiscoverStep },
  { name: "Product owner", view: OwnerStep },
  { name: "Reserve", view: ReserveStep },
] as const;

/** Whether the customer has done what a step asks for. */
function stepDone(
  index: number,
  s: SetupState,
  probes: StepProps["probes"],
  found: StepProps["found"],
) {
  const enabled = s.plans.filter((p) => p.enabled);
  switch (index) {
    case 0:
      return (
        enabled.length > 0 && !!s.repository?.trim() && !!s.workspace?.trim()
      );
    case 1:
      return (
        enabled.length > 0 &&
        enabled.every(
          (p) =>
            found[p.tool]?.result?.signed_in === true ||
            probes[p.tool]?.result?.answered,
        )
      );
    case 2:
      return (
        !!s.product_owner && enabled.some((p) => p.tool === s.product_owner?.tool)
      );
    default:
      return s.completed;
  }
}

export function SetupFlow(props: {
  initial: SetupView;
  onFinished: (view: SetupView) => void;
  /** Present when changing a finished setup; closes without finishing. */
  onCancel?: () => void;
}) {
  const editing = props.initial.state.completed;
  const [state, setState] = useState<SetupState>(props.initial.state);
  const [problems, setProblems] = useState<string[]>(props.initial.problems);
  const [step, setStep] = useState(0);
  const [tools, setTools] = useState<ToolInfo[] | null>(null);
  const [probes, setProbes] = useState<StepProps["probes"]>({});
  const [found, setFound] = useState<StepProps["found"]>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const detect = useCallback(async () => {
    setTools(null);
    try {
      setTools(await (await api()).detectTools());
    } catch (e) {
      setTools([]);
      setError(errorText(e));
    }
  }, []);

  const refreshTools = useCallback(async () => {
    try {
      setTools(await (await api()).detectTools());
    } catch {
      // What is shown stays; the customer can choose Look again.
    }
  }, []);

  useEffect(() => {
    void detect();
  }, [detect]);

  // Show what the tools reported last time straight away.
  useEffect(() => {
    void api()
      .then((a) => a.discoveries())
      .then((all) =>
        setFound((f) => ({
          ...Object.fromEntries(
            all.map((d) => [d.tool, { asking: false, result: d }]),
          ),
          ...f,
        })),
      )
      .catch(() => undefined);
  }, []);

  const discover = useCallback(async (tool: ToolId) => {
    setFound((f) => ({ ...f, [tool]: { asking: true, result: f[tool]?.result ?? null } }));
    try {
      const result = await (await api()).discoverTool(tool);
      setFound((f) => ({ ...f, [tool]: { asking: false, result } }));
    } catch (e) {
      setFound((f) => ({
        ...f,
        [tool]: {
          asking: false,
          result: {
            tool,
            at: 0,
            signed_in: null,
            plan: null,
            credits: null,
            models: [],
            limits: [],
            not_reported: [],
            problem: errorText(e),
          },
        },
      }));
    }
  }, []);

  // As soon as the tools are found, ask each installed one whether it is
  // signed in, so the first step can say so.
  useEffect(() => {
    for (const tool of tools ?? []) {
      if (tool.installed) void discover(tool.id);
    }
  }, [tools, discover]);

  // Signing in happens in another window. When the customer comes back,
  // ask the signed-out tools again.
  const foundNow = useRef(found);
  foundNow.current = found;
  useEffect(() => {
    let last = 0;
    const onReturn = () => {
      if (Date.now() - last < 3000) return;
      last = Date.now();
      for (const [tool, state] of Object.entries(foundNow.current)) {
        if (state?.result?.signed_in === false && !state.asking) {
          void discover(tool as ToolId);
        }
      }
    };
    window.addEventListener("focus", onReturn);
    return () => window.removeEventListener("focus", onReturn);
  }, [discover]);

  const change = (patch: Partial<SetupState>) =>
    setState((s) => ({ ...s, ...patch }));

  const changePlan = (tool: ToolId, patch: Partial<PlanSetup>) =>
    setState((s) => ({
      ...s,
      plans: s.plans.map((p) => (p.tool === tool ? { ...p, ...patch } : p)),
    }));

  const probe = async (tool: ToolId) => {
    setProbes((p) => ({ ...p, [tool]: { running: true, result: null } }));
    try {
      const model =
        state.product_owner?.tool === tool ? state.product_owner.model : null;
      const result = await (await api()).probeTool(tool, model);
      setProbes((p) => ({ ...p, [tool]: { running: false, result } }));
    } catch (e) {
      setProbes((p) => ({
        ...p,
        [tool]: {
          running: false,
          result: {
            tool,
            answered: false,
            message: errorText(e),
            model: null,
            usage: { input_tokens: 0, output_tokens: 0, cached_input_tokens: 0 },
          },
        },
      }));
    }
  };

  /** Saves the choices so far; they survive closing the app mid-setup. */
  const save = async (): Promise<SetupView | null> => {
    setError(null);
    try {
      const saved = await (await api()).saveSetup(state);
      setProblems(saved.problems);
      // The engine tidies what was typed for a service and gives it its
      // short name; take that back.
      setState((s) =>
        JSON.stringify(s.services) === JSON.stringify(saved.state.services)
          ? s
          : { ...s, services: saved.state.services },
      );
      return saved;
    } catch (e) {
      setError(errorText(e));
      return null;
    }
  };

  // A service, an added tool or the choice of tools is saved as soon as it
  // changes, so that it can be tested and chosen right away.
  const services = JSON.stringify([
    state.services,
    state.profiles,
    state.plans.map((p) => [p.tool, p.enabled]),
  ]);
  const savedServices = useRef(services);
  useEffect(() => {
    if (savedServices.current === services) return;
    savedServices.current = services;
    void save();
    // Saving reads the state as it is now; only a change to the services
    // should start it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [services]);

  const go = async (to: number) => {
    setBusy(true);
    const saved = await save();
    setBusy(false);
    if (saved) setStep(to);
  };

  const finish = async () => {
    setBusy(true);
    // A tool may have been signed in since it was last asked.
    await Promise.all(
      Object.entries(found)
        .filter(([, state]) => state?.result?.signed_in === false)
        .map(([tool]) => discover(tool as ToolId)),
    );
    const saved = await save();
    if (saved && saved.problems.length === 0) {
      try {
        props.onFinished(await (await api()).finishSetup());
        return;
      } catch (e) {
        setError(errorText(e));
      }
    }
    setBusy(false);
  };

  const last = step === STEPS.length - 1;
  /** Chosen tools that reported they are signed out. */
  const signedOut = state.plans
    .filter((p) => p.enabled && found[p.tool]?.result?.signed_in === false)
    .map((p) => p.tool);
  const Current = STEPS[step].view;

  return (
    <div className="setup">
      <aside className="setup-rail">
        <div className="intro stack tight">
          <div className="wordmark" style={{ padding: 0 }}>
            <Mark />
            OMNIFORGE
          </div>
          <p className="soft small">
            {editing
              ? "Change your setup. Work in progress is not affected."
              : "Four steps, then you meet your product owner."}
          </p>
        </div>
        <ol className="steps">
          {STEPS.map((s, i) => (
            <li key={s.name}>
              <button
                aria-current={i === step ? "step" : undefined}
                disabled={busy}
                onClick={() => void go(i)}
              >
                <span>{s.name}</span>
                {stepDone(i, state, probes, found) && (
                  <span className="done">Done</span>
                )}
              </button>
            </li>
          ))}
        </ol>
      </aside>

      <div className="setup-body">
        <div className="setup-step">
          <Current
            state={state}
            tools={tools}
            probes={probes}
            found={found}
            discover={discover}
            refreshTools={refreshTools}
            change={change}
            changePlan={changePlan}
            detect={() => void detect()}
            probe={(tool) => void probe(tool)}
          />

          {last && problems.length > 0 && (
            <div className="problem" role="status">
              <strong>Still needed before setup can finish</strong>
              <ul>
                {problems.map((p) => (
                  <li key={p}>{p}</li>
                ))}
              </ul>
            </div>
          )}
          {last &&
            signedOut.map((tool) => (
              <SignInGuide
                key={tool}
                tool={tool}
                onCheck={async () => {
                  await discover(tool);
                  await save();
                }}
              />
            ))}
          {error && (
            <p className="status bad" role="alert">
              {error}
            </p>
          )}
        </div>

        <div className="setup-foot">
          <div className="row">
            {step > 0 && (
              <button className="btn" disabled={busy} onClick={() => void go(step - 1)}>
                Back
              </button>
            )}
            {props.onCancel && (
              <button className="btn quiet" disabled={busy} onClick={props.onCancel}>
                Close
              </button>
            )}
          </div>
          {last ? (
            <div className="row">
              {problems.length > 0 && (
                <button className="btn" disabled={busy} onClick={() => void save()}>
                  Check again
                </button>
              )}
              <button
                className="btn primary"
                disabled={busy}
                onClick={() => void finish()}
              >
                {editing ? "Save setup" : "Finish setup"}
              </button>
            </div>
          ) : (
            <button
              className="btn primary"
              disabled={busy}
              onClick={() => void go(step + 1)}
            >
              Continue
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
