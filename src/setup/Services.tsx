import { useEffect, useState } from "react";

import { api, errorText } from "../api";
import type { Billing, ProbeResult, Service } from "../api";

const onWindows = navigator.userAgent.includes("Windows");

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => (s.charAt(0).toUpperCase() + s.slice(1)).replace(/\.$/, "");

const BILLING: { value: Billing; label: string }[] = [
  { value: "PayPerUse", label: "Billed for what is used" },
  { value: "PrepaidCredits", label: "Credits bought in advance" },
  { value: "Subscription", label: "A subscription" },
  { value: "Local", label: "Runs on this PC, no charge" },
];

const EMPTY = { name: "", address: "", variable: "", models: "", billing: "PayPerUse" as Billing, input: "", output: "" };

/**
 * Model services without a tool of their own: billed per use, a gateway,
 * or a model server on this PC. Codex reaches them. The key stays in a
 * variable on the PC; the app keeps only the variable's name.
 */
export function Services(props: { services: Service[]; onChange: (services: Service[]) => void }) {
  const [form, setForm] = useState(EMPTY);
  const [adding, setAdding] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const add = () => {
    const models = form.models
      .split(/[\n,]/)
      .map((m) => m.trim())
      .filter(Boolean);
    if (!form.name.trim() || !form.address.trim() || models.length === 0) {
      setProblem("Enter a name, the address of the API and at least one model.");
      return;
    }
    const input = Number(form.input);
    const output = Number(form.output);
    const priced = form.input.trim() !== "" && form.output.trim() !== "" && input >= 0 && output >= 0;
    props.onChange([
      ...props.services,
      {
        id: "",
        name: form.name.trim(),
        base_url: form.address.trim(),
        key_variable: form.variable.trim() || null,
        models,
        billing: form.billing,
        price: priced
          ? {
              input_per_million: input,
              output_per_million: output,
              cached_input_per_million: null,
              currency: "USD",
              basis: "Entered",
            }
          : null,
      },
    ]);
    setForm(EMPTY);
    setProblem(null);
    setAdding(false);
  };

  const set = (patch: Partial<typeof EMPTY>) => setForm((f) => ({ ...f, ...patch }));

  return (
    <section className="stack" aria-label="Other AI services">
      <div className="stack tight">
        <h2>Other AI services</h2>
        <p className="soft">
          A service with no tool of its own can be added here: one billed for
          what is used, a gateway, or a model server on this PC. AIOrg reaches
          it through Codex. The key stays in a variable on your PC that Codex
          reads. AIOrg keeps the variable's name and never the key.
        </p>
      </div>

      {props.services.map((service, i) => (
        <ServiceRow
          key={`${service.name}-${i}`}
          service={service}
          onRemove={() => props.onChange(props.services.filter((_, n) => n !== i))}
        />
      ))}

      {adding ? (
        <div className="panel stack">
          <div className="field">
            <label htmlFor="service-name">Name</label>
            <input id="service-name" className="input" value={form.name} placeholder="OpenRouter" onChange={(e) => set({ name: e.target.value })} />
          </div>
          <div className="field">
            <label htmlFor="service-address">Address of its API</label>
            <input id="service-address" className="input" value={form.address} placeholder="https://openrouter.ai/api/v1" onChange={(e) => set({ address: e.target.value })} />
          </div>
          <div className="field">
            <label htmlFor="service-variable">Variable that holds the key</label>
            <input id="service-variable" className="input" value={form.variable} placeholder="OPENROUTER_API_KEY" onChange={(e) => set({ variable: e.target.value })} />
            <span className="hint">
              The variable's name, not the key itself. Leave it empty for a
              model server on this PC that needs no key.
            </span>
          </div>
          <div className="field">
            <label htmlFor="service-models">Models</label>
            <textarea id="service-models" className="input" value={form.models} placeholder="One per line, by the names the service gives them" onChange={(e) => set({ models: e.target.value })} />
          </div>
          <div className="field">
            <label htmlFor="service-billing">How it is paid for</label>
            <select id="service-billing" className="input" value={form.billing} onChange={(e) => set({ billing: e.target.value as Billing })}>
              {BILLING.map((b) => (
                <option key={b.value} value={b.value}>
                  {b.label}
                </option>
              ))}
            </select>
          </div>
          {form.billing === "PayPerUse" && (
            <div className="row">
              <div className="field">
                <label htmlFor="service-input">Price per million tokens in, in US dollars</label>
                <input id="service-input" className="input" inputMode="decimal" value={form.input} onChange={(e) => set({ input: e.target.value })} />
              </div>
              <div className="field">
                <label htmlFor="service-output">Price per million tokens out</label>
                <input id="service-output" className="input" inputMode="decimal" value={form.output} onChange={(e) => set({ output: e.target.value })} />
              </div>
            </div>
          )}
          {problem && (
            <p className="status bad" role="alert">
              <span className="dot bad" />
              <span>{problem}</span>
            </p>
          )}
          <div className="row">
            <button className="btn primary" onClick={add}>
              Add this service
            </button>
            <button className="btn quiet" onClick={() => setAdding(false)}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <div>
          <button className="btn" onClick={() => setAdding(true)}>
            Add a service
          </button>
        </div>
      )}

      {props.services.length > 0 && (
        <p className="later">
          A service's models can be tested here and chosen for the product
          owner. What they cost is saved but not yet shown or used to choose
          between models.
        </p>
      )}
    </section>
  );
}

function ServiceRow({ service, onRemove }: { service: Service; onRemove: () => void }) {
  const [keySet, setKeySet] = useState<boolean | null>(null);
  const [testing, setTesting] = useState<string | null>(null);
  const [results, setResults] = useState<Record<string, ProbeResult | string>>({});
  const variable = service.key_variable;

  useEffect(() => {
    if (!variable) return;
    void api()
      .then((a) => a.keyVariableSet(variable))
      .then(setKeySet)
      .catch(() => setKeySet(null));
  }, [variable]);

  const test = async (model: string) => {
    setTesting(model);
    try {
      const result = await (await api()).probeTool("Codex", `${service.id}::${model}`);
      setResults((r) => ({ ...r, [model]: result }));
    } catch (e) {
      setResults((r) => ({ ...r, [model]: errorText(e) }));
    }
    setTesting(null);
  };

  return (
    <div className="panel stack tight">
      <div className="row spread">
        <strong>{service.name}</strong>
        <button className="btn quiet" onClick={onRemove}>
          Remove
        </button>
      </div>
      <span className="soft small">{service.base_url}</span>
      {variable && keySet === false && (
        <div className="stack tight">
          <span className="status bad">
            <span className="dot bad" />
            <span>
              The variable {variable} is not set for AIOrg, so Codex has no
              key for this service.
            </span>
          </span>
          <p className="small">
            {onWindows ? (
              <>
                Open a terminal and run <code>setx {variable} "your key"</code>,
                then close AIOrg and open it again.
              </>
            ) : (
              <>
                Add <code>export {variable}="your key"</code> to your shell
                profile, sign in again, then open AIOrg again.
              </>
            )}
          </p>
        </div>
      )}
      {variable && keySet && (
        <span className="status">
          <span className="dot ok" />
          The variable {variable} is set.
        </span>
      )}
      <ul className="plain" style={{ listStyle: "none", padding: 0 }}>
        {service.models.map((model) => {
          const result = results[model];
          return (
            <li key={model} className="stack tight" style={{ padding: "4px 0" }}>
              <div className="row spread">
                <span>{model}</span>
                <button
                  className="btn"
                  disabled={testing !== null || !service.id}
                  onClick={() => void test(model)}
                >
                  {result ? "Test again" : "Send test message"}
                </button>
              </div>
              {testing === model && (
                <div className="working small" role="status">
                  <span className="dot" />
                  Asking {model} through Codex.
                </div>
              )}
              {result && testing !== model && (
                <span className={`status small ${typeof result !== "string" && result.answered ? "" : "bad"}`}>
                  <span className={`dot ${typeof result !== "string" && result.answered ? "ok" : "bad"}`} />
                  <span>
                    {typeof result === "string"
                      ? result
                      : result.answered
                        ? "Answered the test message."
                        : `Did not answer the test message. ${sentence(result.message)}.`}
                  </span>
                </span>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
