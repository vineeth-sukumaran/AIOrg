import { useEffect, useState } from "react";

import { api, errorText, TOOL_NAMES } from "../api";
import type { Billing, KeyState, ProbeResult, Service, ToolId } from "../api";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => (s.charAt(0).toUpperCase() + s.slice(1)).replace(/\.$/, "");

const BILLING: { value: Billing; label: string }[] = [
  { value: "PayPerUse", label: "Billed for what is used" },
  { value: "PrepaidCredits", label: "Credits bought in advance" },
  { value: "Subscription", label: "A subscription" },
  { value: "Local", label: "Runs on this PC, no charge" },
];

const EMPTY = { name: "", address: "", variable: "", models: "", billing: "PayPerUse" as Billing, input: "", output: "" };

/** Services whose address and usual key variable are known, to save typing. */
const KNOWN: { label: string; name: string; address: string; variable: string; billing: Billing }[] = [
  { label: "OpenRouter", name: "OpenRouter", address: "https://openrouter.ai/api/v1", variable: "OPENROUTER_API_KEY", billing: "PayPerUse" },
  { label: "Google Gemini API", name: "Gemini API", address: "https://generativelanguage.googleapis.com/v1beta/openai", variable: "GEMINI_API_KEY", billing: "PayPerUse" },
  { label: "LiteLLM on this PC", name: "LiteLLM", address: "http://localhost:4000/v1", variable: "LITELLM_API_KEY", billing: "PayPerUse" },
  { label: "Ollama on this PC", name: "Ollama", address: "http://localhost:11434/v1", variable: "", billing: "Local" },
];

/**
 * Model services without a tool of their own: billed per use, a gateway,
 * or a model server on this PC. Codex reaches them. The key stays in a
 * variable on the PC; the app keeps only the variable's name.
 */
export function Services(props: {
  services: Service[];
  /** The tools chosen above that can reach a service. */
  carriers: ToolId[];
  onChange: (services: Service[]) => void;
}) {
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
          what is used, a gateway, or a model server on this PC. OmniForge reaches
          it through Codex or OpenCode, whichever you chose above. The key
          stays in a variable on your PC that the tool reads. OmniForge keeps the
          variable's name and never the key.
        </p>
      </div>

      {props.services.map((service, i) => (
        <ServiceRow
          key={`${service.name}-${i}`}
          service={service}
          carriers={props.carriers}
          onRemove={() => props.onChange(props.services.filter((_, n) => n !== i))}
        />
      ))}

      {adding ? (
        <div className="panel stack">
          <div className="field">
            <label htmlFor="service-known">Service</label>
            <select
              id="service-known"
              className="input"
              defaultValue=""
              onChange={(e) => {
                const known = KNOWN.find((k) => k.label === e.target.value);
                if (known) {
                  set({ name: known.name, address: known.address, variable: known.variable, billing: known.billing });
                }
              }}
            >
              <option value="">Another service: fill in below</option>
              {KNOWN.map((k) => (
                <option key={k.label} value={k.label}>
                  {k.label}
                </option>
              ))}
            </select>
          </div>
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

function ServiceRow({
  service,
  carriers,
  onRemove,
}: {
  service: Service;
  carriers: ToolId[];
  onRemove: () => void;
}) {
  const [key, setKey] = useState<KeyState | null>(null);
  const [keySteps, setKeySteps] = useState<string | null>(null);
  /** The model and tool being tested now, as "model via tool". */
  const [testing, setTesting] = useState<string | null>(null);
  const [results, setResults] = useState<Record<string, ProbeResult | string>>({});
  const variable = service.key_variable;

  const checkKey = () => {
    if (!variable) return;
    void api()
      .then((a) => a.keyState(variable))
      .then(setKey)
      .catch(() => setKey(null));
  };
  useEffect(checkKey, [variable]);

  const enterKey = async () => {
    if (!variable) return;
    try {
      setKeySteps((await (await api()).openKeyEntry(variable, service.name)).steps);
    } catch (e) {
      // Where no window can be opened, the engine says how to do it by hand.
      setKeySteps(sentence(errorText(e)) + ".");
    }
  };

  const test = async (model: string, tool: ToolId) => {
    const which = `${model} via ${tool}`;
    setTesting(which);
    try {
      const result = await (await api()).probeTool(tool, `${service.id}::${model}`);
      setResults((r) => ({ ...r, [which]: result }));
    } catch (e) {
      setResults((r) => ({ ...r, [which]: errorText(e) }));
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
      {variable && key && !key.saved && (
        <div className="stack tight">
          <span className="status bad">
            <span className="dot bad" />
            <span>No key yet. It goes in the variable {variable} on this PC.</span>
          </span>
          <div className="row">
            <button className="btn primary" onClick={() => void enterKey()}>
              Enter the key
            </button>
            <button className="btn quiet" onClick={checkKey}>
              Check again
            </button>
          </div>
          {keySteps && <p className="small">{keySteps}</p>}
          {!keySteps && (
            <span className="soft small">
              A window opens where you paste the key. It is saved to your
              account on this PC and does not pass through OmniForge.
            </span>
          )}
        </div>
      )}
      {variable && key && key.saved && !key.in_app && (
        <span className="status">
          <span className="dot busy" />
          <span>
            The key is saved. Close OmniForge and open it again so it can be used.
          </span>
        </span>
      )}
      {variable && key?.in_app && (
        <span className="status">
          <span className="dot ok" />
          The variable {variable} is set.
        </span>
      )}
      <ul className="plain" style={{ listStyle: "none", padding: 0 }}>
        {service.models.map((model) => (
          <li key={model} className="stack tight" style={{ padding: "4px 0" }}>
            <div className="row spread">
              <span>{model}</span>
              <span className="row">
                {carriers.map((tool) => (
                  <button
                    key={tool}
                    className="btn"
                    disabled={testing !== null || !service.id}
                    onClick={() => void test(model, tool)}
                  >
                    Test through {TOOL_NAMES[tool]}
                  </button>
                ))}
              </span>
            </div>
            {carriers.length === 0 && (
              <span className="soft small">
                Choose Codex or OpenCode above to reach this service.
              </span>
            )}
            {carriers.map((tool) => {
              const which = `${model} via ${tool}`;
              const result = results[which];
              const ok = typeof result !== "string" && result?.answered;
              if (testing === which) {
                return (
                  <div key={tool} className="working small" role="status">
                    <span className="dot" />
                    Asking {model} through {TOOL_NAMES[tool]}.
                  </div>
                );
              }
              if (!result) return null;
              return (
                <span key={tool} className={`status small ${ok ? "" : "bad"}`}>
                  <span className={`dot ${ok ? "ok" : "bad"}`} />
                  <span>
                    {typeof result === "string"
                      ? result
                      : result.answered
                        ? `Answered through ${TOOL_NAMES[tool]}.`
                        : `Did not answer through ${TOOL_NAMES[tool]}. ${sentence(result.message)}.`}
                  </span>
                </span>
              );
            })}
          </li>
        ))}
      </ul>
    </div>
  );
}
