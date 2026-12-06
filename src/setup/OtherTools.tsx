import { useEffect, useRef, useState } from "react";

import { api, errorText } from "../api";
import type {
  KnownAction,
  KnownTool,
  ProbeResult,
  Update,
  Profile,
  ProductOwnerChoice,
  ToolId,
} from "../api";
import { toolAndModel } from "../format";
import { ToolUpdate } from "../ToolUpdate";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => (s.charAt(0).toUpperCase() + s.slice(1)).replace(/\.$/, "");

/** The command as the customer would type it. */
function commandLine(p: Profile): string {
  const model = p.model_args.map((a) => a.replace("{model}", "<model>"));
  // A prompt given as an argument goes where the profile says {prompt},
  // or after the tool's own arguments. The engine places it the same way.
  const placed = p.args.some((a) => a.includes("{prompt}"));
  const own = p.args.map((a) => a.replace("{prompt}", "<the prompt>"));
  const args =
    p.prompt === "Stdin" || placed ? [...own, ...model] : [...own, "<the prompt>", ...model];
  const shown = [p.command, ...args.map((a) => (a.includes(" ") ? `"${a}"` : a))].join(" ");
  return p.prompt === "Stdin" ? `${shown}   (the prompt goes in on standard input)` : shown;
}

/** A command's name without its folder or ending, as a customer types it. */
const stem = (command: string) =>
  (command.split(/[\\/]/).pop() ?? command).replace(/\.(exe|cmd|bat)$/i, "").toLowerCase();

const WATCH_EVERY_MS = 2000;
const WATCH_FOR_MS = 10 * 60 * 1000;

/**
 * AI tools beyond the ones OmniForge has built in. Any tool that runs from
 * a command line can be added: a model the customer has connected reads the
 * tool's own help text and proposes how to run it; the customer sees the
 * exact command and a test run, and accepts it.
 *
 * Tools OmniForge knows by name are also looked for. One that is found gets
 * a button; one whose maker's desktop app is installed instead is told
 * apart from it, with a button that installs the command-line tool.
 */
export function OtherTools(props: {
  profiles: Profile[];
  /** Built-in tools that are chosen and signed in: one of them reads the help. */
  usable: ToolId[];
  /** The product owner's tool and model, which reads the help if it may. */
  prefer: ProductOwnerChoice | null;
  /** The versions of the tools on this PC, known ones among them. */
  updates: Update[];
  /** Asks for the versions again, after a tool was installed or updated. */
  onUpdated: () => Promise<void>;
  onChange: (profiles: Profile[]) => void;
}) {
  const [known, setKnown] = useState<KnownTool[] | null>(null);
  const [command, setCommand] = useState("");
  const [busy, setBusy] = useState<"reader" | "propose" | "check" | null>(null);
  const [reader, setReader] = useState<ProductOwnerChoice | null>(null);
  const [proposal, setProposal] = useState<Profile | null>(null);
  const [check, setCheck] = useState<ProbeResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** The window open for a known tool, and what to do in it. */
  const [opened, setOpened] = useState<{
    id: string;
    action: KnownAction;
    steps: string;
    at: number;
  } | null>(null);

  const look = async () => {
    try {
      const found = await (await api()).knownTools();
      setKnown(found);
      return found;
    } catch {
      setKnown([]);
      return [];
    }
  };
  useEffect(() => {
    void look();
  }, []);

  /**
   * The model that reads a help text: one that has passed the entrance
   * test. If none has, the first usable tool takes the test now.
   */
  const findReader = async (): Promise<ProductOwnerChoice> => {
    const a = await api();
    const results = (await a.entranceResults()).filter(
      (r) => r.passed && props.usable.includes(r.tool),
    );
    const owner = props.prefer;
    if (owner && results.some((r) => r.tool === owner.tool && r.model === (owner.model || null))) {
      return owner;
    }
    const passed = results[results.length - 1];
    if (passed) return { tool: passed.tool, model: passed.model };
    const first = props.usable[0];
    if (!first) {
      throw new Error(
        "choose one of the tools above and sign in to it first: its model reads the new tool's help text",
      );
    }
    setBusy("reader");
    setReader({ tool: first, model: null });
    const tested = await a.entranceTest(first, null);
    if (!tested.passed) {
      throw new Error(
        `${toolAndModel(first, null)} did not pass the entrance test, so it cannot read the help text. Choose and test a model on the product owner step, then come back`,
      );
    }
    return { tool: first, model: null };
  };

  const test = async (profile: Profile) => {
    setBusy("check");
    setError(null);
    try {
      setCheck(await (await api()).profileCheck(profile));
    } catch (e) {
      setError(sentence(errorText(e)) + ".");
    }
    setBusy(null);
  };

  const propose = async (name: string) => {
    if (!name.trim() || busy) return;
    setError(null);
    setProposal(null);
    setCheck(null);
    try {
      // The command is looked for first: no model is asked about a tool
      // that is not there.
      await (await api()).profileCommand(name.trim());
      const by = await findReader();
      setReader(by);
      setBusy("propose");
      const proposed = await (await api()).profilePropose(name.trim(), by.tool, by.model);
      setProposal(proposed);
      // One test run straight away: the customer decides on a result.
      await test(proposed);
    } catch (e) {
      setError(sentence(errorText(e)) + ".");
      setBusy(null);
    }
  };

  const openFor = async (id: string, action: KnownAction) => {
    setError(null);
    try {
      const { steps } = await (await api()).openKnown(id, action);
      setOpened({ id, action, steps, at: Date.now() });
    } catch (e) {
      setError(sentence(errorText(e)) + ".");
    }
  };

  // When the customer has closed the window, carry on by itself: look for
  // the tool after an install, test it after a sign-in or an update.
  const after = useRef<(done: NonNullable<typeof opened>) => Promise<void>>(async () => {});
  after.current = async (done) => {
    const found = await look();
    void props.onUpdated();
    const tool = found.find((k) => k.id === done.id);
    if (!tool?.path) return;
    if (proposal && stem(proposal.command) === tool.command) await test(proposal);
    else if (!props.profiles.some((p) => stem(p.command) === tool.command))
      await propose(tool.command);
  };
  useEffect(() => {
    if (!opened) return;
    let stopped = false;
    const timer = setInterval(() => {
      void (async () => {
        const a = await api();
        const open = await a.knownWindowOpen(opened.id);
        // An install can also be seen by the command turning up.
        const installed =
          opened.action === "Install" &&
          (await a.knownTools()).some((k) => k.id === opened.id && k.path);
        if (stopped) return;
        if (!open || installed || Date.now() - opened.at > WATCH_FOR_MS) {
          stopped = true;
          clearInterval(timer);
          setOpened(null);
          if (Date.now() - opened.at <= WATCH_FOR_MS) await after.current(opened);
        }
      })().catch(() => undefined);
    }, WATCH_EVERY_MS);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, [opened]);

  const accept = () => {
    if (!proposal) return;
    props.onChange([...props.profiles.filter((p) => p.id !== proposal.id), proposal]);
    setProposal(null);
    setCheck(null);
    setCommand("");
  };

  const added = (k: KnownTool) => props.profiles.some((p) => stem(p.command) === k.command);
  /** Known tools worth showing: on this PC, or with the maker's app on it. */
  const shown = (known ?? []).filter((k) => k.path || k.apps.length > 0);
  const knownOf = (profile: Profile) => (known ?? []).find((k) => k.command === stem(profile.command));
  const waiting = (k: KnownTool) => (opened?.id === k.id ? opened : null);

  return (
    <section className="stack tight" aria-label="Other AI tools">
      <div className="row spread">
        <h2>Other AI tools</h2>
        <button className="btn" onClick={() => void look()} disabled={known === null}>
          Look again
        </button>
      </div>
      <p className="soft">
        OmniForge can use any AI tool that runs from a command line. Give its
        command, and a model you have connected reads the tool's own help
        text and works out how to run it. You see the exact command and a
        test run before you add it.
      </p>

      {shown.map((k) => {
        const w = waiting(k);
        if (!k.path) {
          return (
            <div className="panel stack tight" key={k.id}>
              <span>
                {k.apps.join(" and ")} {k.apps.length === 1 ? "is" : "are"} installed.{" "}
                {k.apps.length === 1 ? "It is a desktop app" : "They are desktop apps"}, and
                OmniForge can only start tools that run from a command line. The
                command-line tool of the same maker is <strong>{k.name}</strong>.
              </span>
              <div className="row">
                {k.install_command && (
                  <button
                    className={w ? "btn" : "btn primary"}
                    onClick={() => void openFor(k.id, "Install")}
                  >
                    {w ? `Open the install for ${k.name} again` : `Install ${k.name}`}
                  </button>
                )}
                <button
                  className="btn quiet"
                  onClick={() => void api().then((a) => a.openExternal(k.page))}
                >
                  Open its install page
                </button>
              </div>
              {w ? (
                <>
                  <span className="working small">
                    <span className="dot" />
                    Waiting for the install. OmniForge looks for {k.name} by itself
                    when it is done.
                  </span>
                  <span className="small">{w.steps}</span>
                </>
              ) : (
                k.install_command && (
                  <span className="soft small">
                    Install runs the maker's own command in a window you can
                    watch: <code>{k.install_command}</code>
                  </span>
                )
              )}
            </div>
          );
        }
        return (
          <div className="panel stack tight" key={k.id}>
            <div className="row spread">
              <strong>
                {k.name} <span className="soft small">by {k.maker}</span>
              </strong>
              <span className="status small">
                <span className="dot ok" />
                <span>
                  Found{k.version ? `: ${k.version}` : ""}
                  {added(k) ? ". Added." : ""}
                </span>
              </span>
            </div>
            <div className="row">
              {!added(k) && (
                <button
                  className="btn primary"
                  disabled={busy !== null}
                  onClick={() => void propose(k.command)}
                >
                  Add {k.name}
                </button>
              )}
              <button className="btn" onClick={() => void openFor(k.id, "SignIn")}>
                Sign in to {k.name}
              </button>
            </div>
            {props.updates
              .filter((u) => u.id === k.id)
              .map((u) => (
                <ToolUpdate
                  key={u.id}
                  update={u}
                  onDone={async () => {
                    await Promise.all([look(), props.onUpdated()]);
                  }}
                />
              ))}
            {w && (
              <>
                <span className="working small">
                  <span className="dot" />
                  Waiting for you to close the window. OmniForge carries on by
                  itself when you have.
                </span>
                <span className="small">{w.steps}</span>
              </>
            )}
          </div>
        );
      })}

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
        <label htmlFor="other-command">Add a tool by its command</label>
        <div className="with-button">
          <input
            id="other-command"
            className="input"
            value={command}
            placeholder="As you would type it in a terminal"
            onChange={(e) => setCommand(e.target.value)}
          />
          <button
            className="btn"
            disabled={busy !== null || !command.trim()}
            onClick={() => void propose(command)}
          >
            Read its help
          </button>
        </div>
      </div>

      {busy === "reader" && reader && (
        <div className="working" role="status">
          <span className="dot" />
          First giving {toolAndModel(reader.tool, reader.model)} the entrance
          test, so that it may read the help text. This takes about a minute.
        </div>
      )}
      {busy === "propose" && reader && (
        <div className="working" role="status">
          <span className="dot" />
          {toolAndModel(reader.tool, reader.model)} is reading the tool's help
          text and working out how to run it. This runs one session.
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
            <button
              className="btn"
              disabled={busy !== null}
              onClick={() => void test(proposal)}
            >
              {check ? "Test it again" : "Test it"}
            </button>
            {knownOf(proposal) && check && !check.answered && (
              <button
                className="btn"
                disabled={busy !== null}
                onClick={() => void openFor(knownOf(proposal)!.id, "SignIn")}
              >
                Sign in to {knownOf(proposal)!.name}
              </button>
            )}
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
