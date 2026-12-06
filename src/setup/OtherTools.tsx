import { useState } from "react";

import { api, errorText } from "../api";
import type { ProbeResult, Profile, ProductOwnerChoice } from "../api";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => (s.charAt(0).toUpperCase() + s.slice(1)).replace(/\.$/, "");

/** The command as the customer would type it. */
function commandLine(p: Profile): string {
  const args = [...p.args, ...p.model_args.map((a) => a.replace("{model}", "<model>"))];
  const shown = [p.command, ...args.map((a) => (a.includes(" ") ? `"${a}"` : a))].join(" ");
  return p.prompt === "Stdin"
    ? `${shown}   (the prompt goes in on standard input)`
    : `${shown} "<the prompt>"`;
}

/**
 * Command-line AI tools the app has no built-in knowledge of. The model
 * chosen as product owner reads the tool's own help text and proposes how
 * to run it; the customer sees the exact command, tests it and accepts it.
 */
export function OtherTools(props: {
  profiles: Profile[];
  /** The model that reads the help text: the product owner chosen above. */
  reader: ProductOwnerChoice;
  onChange: (profiles: Profile[]) => void;
}) {
  const [command, setCommand] = useState("");
  const [busy, setBusy] = useState<"propose" | "check" | null>(null);
  const [proposal, setProposal] = useState<Profile | null>(null);
  const [check, setCheck] = useState<ProbeResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const propose = async () => {
    if (!command.trim() || busy) return;
    setBusy("propose");
    setError(null);
    setProposal(null);
    setCheck(null);
    try {
      setProposal(
        await (await api()).profilePropose(command.trim(), props.reader.tool, props.reader.model),
      );
    } catch (e) {
      setError(sentence(errorText(e)) + ".");
    }
    setBusy(null);
  };

  const test = async () => {
    if (!proposal || busy) return;
    setBusy("check");
    setError(null);
    try {
      setCheck(await (await api()).profileCheck(proposal));
    } catch (e) {
      setError(sentence(errorText(e)) + ".");
    }
    setBusy(null);
  };

  const accept = () => {
    if (!proposal) return;
    props.onChange([...props.profiles.filter((p) => p.id !== proposal.id), proposal]);
    setProposal(null);
    setCheck(null);
    setCommand("");
  };

  return (
    <section className="stack tight" aria-label="Other command-line tools">
      <h2>Connect another command-line tool</h2>
      <p className="soft">
        For an AI tool OmniForge does not know yet. The model chosen above reads
        the tool's own help text and works out how to run it. You see the
        exact command, test it and decide.
      </p>

      {props.profiles.map((p) => (
        <div className="panel stack tight" key={p.id}>
          <div className="row spread">
            <strong>{p.name}</strong>
            <button
              className="btn quiet"
              onClick={() => props.onChange(props.profiles.filter((x) => x.id !== p.id))}
            >
              Remove
            </button>
          </div>
          <code>{commandLine(p)}</code>
        </div>
      ))}

      <div className="field" style={{ maxWidth: 480 }}>
        <label htmlFor="other-command">The tool's command</label>
        <div className="with-button">
          <input
            id="other-command"
            className="input"
            value={command}
            placeholder="As you would type it in a terminal"
            onChange={(e) => setCommand(e.target.value)}
          />
          <button className="btn" disabled={busy !== null || !command.trim()} onClick={() => void propose()}>
            Read its help
          </button>
        </div>
      </div>

      {busy === "propose" && (
        <div className="working" role="status">
          <span className="dot" />
          Reading the tool's help text and working out how to run it. This
          runs a session of the model chosen above.
        </div>
      )}
      {error && (
        <p className="status bad" role="alert">
          <span className="dot bad" />
          <span>{error}</span>
        </p>
      )}

      {proposal && (
        <div className="panel stack tight">
          <strong>{proposal.name}</strong>
          <span className="small">OmniForge would run it like this:</span>
          <code>{commandLine(proposal)}</code>
          {busy === "check" && (
            <div className="working small" role="status">
              <span className="dot" />
              Running it once with a short test message.
            </div>
          )}
          {check && busy !== "check" && (
            <span className={`status small ${check.answered ? "" : "bad"}`}>
              <span className={`dot ${check.answered ? "ok" : "bad"}`} />
              <span>
                {check.answered
                  ? `It answered the test message: ${check.message.slice(0, 80)}`
                  : `It did not answer the test message. ${sentence(check.message)}.`}
              </span>
            </span>
          )}
          <div className="row">
            <button className="btn" disabled={busy !== null} onClick={() => void test()}>
              {check ? "Test it again" : "Test it"}
            </button>
            <button className="btn primary" disabled={busy !== null || !check?.answered} onClick={accept}>
              Add this tool
            </button>
            <button className="btn quiet" disabled={busy !== null} onClick={() => setProposal(null)}>
              Discard
            </button>
          </div>
        </div>
      )}

      <p className="later">
        A tool added this way is used for conversation and planning only, in
        OmniForge's own folder and not in your workspace: OmniForge cannot yet check
        that such a tool leaves files alone. What it uses is not counted, and
        it does not report its plan or limits.
      </p>
    </section>
  );
}
