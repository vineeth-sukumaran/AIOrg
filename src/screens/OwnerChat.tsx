import { useEffect, useRef, useState } from "react";

import { Answer } from "../Answer";
import { api, errorText, TOOL_NAMES } from "../api";
import type { ChatTurn, ProductOwnerChoice } from "../api";
import { toolAndModel, usageText } from "../format";
import { SignInGuide } from "../setup/SignInGuide";

/** The conversation between the customer and the product owner. */
export function OwnerChat(props: {
  owner: ProductOwnerChoice | null;
  /** What the product owner is doing right now, if anything. */
  working: string | null;
  onAnswered: () => void;
}) {
  const [turns, setTurns] = useState<ChatTurn[] | null>(null);
  const [draft, setDraft] = useState("");
  /** The message being answered right now, shown until the answer arrives. */
  const [pending, setPending] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** True when a message failed and the tool then said it is signed out. */
  const [signedOut, setSignedOut] = useState(false);
  const end = useRef<HTMLDivElement>(null);

  /** Asks the product owner's tool whether it is signed in. */
  const checkSignIn = async () => {
    if (!props.owner) return;
    try {
      const reported = await (await api()).discoverTool(props.owner.tool);
      setSignedOut(reported.signed_in === false);
    } catch {
      setSignedOut(false);
    }
  };

  const load = async () => {
    try {
      setTurns((await (await api()).chatHistory()).turns);
    } catch (e) {
      setTurns([]);
      setError(errorText(e));
    }
  };

  useEffect(() => {
    void load();
  }, []);

  // The product owner may be at work on something this screen did not
  // start, or started before it was last opened. Show the result when done.
  const elsewhere = pending === null ? props.working : null;
  const wasWorking = useRef(false);
  useEffect(() => {
    if (wasWorking.current && !elsewhere) void load();
    wasWorking.current = elsewhere !== null;
  }, [elsewhere]);

  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [turns, pending, props.working]);

  const send = async () => {
    const message = draft.trim();
    if (!message || pending !== null) return;
    setError(null);
    setPending(message);
    setDraft("");
    try {
      await (await api()).chatSend(message);
      await load();
      props.onAnswered();
    } catch (e) {
      // Nothing was saved, so hand the message back for another try.
      setDraft(message);
      setError(errorText(e));
      void checkSignIn();
    }
    setPending(null);
  };

  const toolName = props.owner ? TOOL_NAMES[props.owner.tool] : "the tool";
  const empty = turns !== null && turns.length === 0 && pending === null;

  return (
    <div className="chat">
      <header className="chat-head stack tight">
        <h1>Product owner</h1>
        <p className="soft">
          {toolAndModel(props.owner?.tool ?? null, props.owner?.model ?? null)}
        </p>
        <p className="soft">
          When the goals are clear, open Plan and have the product owner draft
          the plan for your approval.
        </p>
      </header>

      <div className="chat-log" aria-live="polite">
        {empty && (
          <div className="chat-empty stack tight">
            <h2>Say what you want to build</h2>
            <p className="soft">
              The product owner asks questions until the goals are clear, then
              proposes features and the order to build them in.
            </p>
          </div>
        )}
        {turns?.map((turn, i) => (
          <Turn key={i} turn={turn} />
        ))}
        {pending !== null && (
          <>
            <div className="turn">
              <div className="who">You</div>
              <div className="said">{pending}</div>
            </div>
            <div className="turn owner">
              <div className="who">Product owner</div>
              <div className="working" role="status">
                <span className="dot" />
                Working on an answer. This can take a few minutes.
              </div>
            </div>
          </>
        )}
        {elsewhere && (
          <div className="turn owner">
            <div className="who">Product owner</div>
            <div className="working" role="status">
              <span className="dot" />
              {elsewhere}. This can take a few minutes.
            </div>
          </div>
        )}
        <div ref={end} />
      </div>

      <form
        className="composer"
        onSubmit={(e) => {
          e.preventDefault();
          void send();
        }}
      >
        {error && (
          <p className="status bad" role="alert">
            <span className="dot bad" />
            <span>The message was not sent. {error}</span>
          </p>
        )}
        {signedOut && props.owner && (
          <SignInGuide tool={props.owner.tool} onCheck={() => void checkSignIn()} />
        )}
        <label className="label" htmlFor="message">
          Your message
        </label>
        <textarea
          id="message"
          className="input"
          value={draft}
          placeholder="Describe what you want, or answer the product owner's questions"
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <div className="row spread">
          <span className="soft small">
            Each message runs one session of {toolName} on your subscription.
            Ctrl+Enter sends.
          </span>
          <button
            className="btn primary"
            type="submit"
            disabled={pending !== null || elsewhere !== null || !draft.trim()}
          >
            Send
          </button>
        </div>
      </form>
    </div>
  );
}

function Turn({ turn }: { turn: ChatTurn }) {
  const owner = turn.speaker === "ProductOwner";
  return (
    <div className={`turn ${owner ? "owner" : ""}`}>
      <div className="who">{owner ? "Product owner" : "You"}</div>
      <div>
        {owner ? <Answer text={turn.text} /> : <div className="said">{turn.text}</div>}
        {owner && turn.usage && (
          <div className="used">Used {usageText(turn.usage)}</div>
        )}
      </div>
    </div>
  );
}
