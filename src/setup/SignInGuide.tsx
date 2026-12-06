import { useEffect, useRef, useState } from "react";

import { api, errorText, TOOL_NAMES } from "../api";
import type { ToolId } from "../api";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** How long after the button the tool is asked again by itself. */
export const WATCH_EVERY_MS = 4000;
export const WATCH_FOR_MS = 10 * 60 * 1000;

/**
 * Shown for a tool that is installed but not signed in. One button opens
 * the tool's own sign-in in a window; the customer signs in there, and
 * OmniForge sees nothing of it. After the button, the tool is asked again every
 * few seconds, so the customer never has to come back and press anything.
 * The guide is taken away by whoever shows it once the tool is signed in.
 */
export function SignInGuide(props: {
  tool: ToolId;
  /** Asks the tool again whether it is signed in. */
  onCheck: () => void | Promise<void>;
  /** Why signing in matters here, when it is not plain from the place. */
  why?: string;
}) {
  const name = TOOL_NAMES[props.tool];
  const [steps, setSteps] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);
  /** When the sign-in window was opened; null while not watching. */
  const [watching, setWatching] = useState<number | null>(null);
  const [gaveUp, setGaveUp] = useState(false);

  const check = useRef(props.onCheck);
  check.current = props.onCheck;

  useEffect(() => {
    if (watching === null) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const again = async () => {
      if (stopped) return;
      if (Date.now() - watching > WATCH_FOR_MS) {
        setWatching(null);
        setGaveUp(true);
        return;
      }
      try {
        await check.current();
      } catch {
        // Asked again on the next round.
      }
      if (!stopped) timer = setTimeout(() => void again(), WATCH_EVERY_MS);
    };
    timer = setTimeout(() => void again(), WATCH_EVERY_MS);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [watching]);

  const open = async () => {
    setOpening(true);
    setError(null);
    setGaveUp(false);
    try {
      setSteps((await (await api()).openSignIn(props.tool)).steps);
      setWatching(Date.now());
    } catch (e) {
      setError(sentence(errorText(e)));
    }
    setOpening(false);
  };

  return (
    <div className="stack tight" role="status">
      <span className="status bad">
        <span className="dot bad" />
        <span>
          {name} is not signed in. {props.why ?? `OmniForge cannot use it until you sign in to it once.`}
        </span>
      </span>
      <div className="row">
        <button
          className={steps ? "btn" : "btn primary"}
          disabled={opening}
          onClick={() => void open()}
        >
          {steps ? `Open the sign-in for ${name} again` : `Sign in to ${name}`}
        </button>
        {!watching && (
          <button className="btn" onClick={() => void props.onCheck()}>
            Check again
          </button>
        )}
      </div>
      {watching !== null && (
        <span className="working small">
          <span className="dot" />
          Waiting for you to sign in. OmniForge carries on by itself when you have.
        </span>
      )}
      {steps && <span className="small">{steps}</span>}
      {gaveUp && (
        <span className="small">
          OmniForge stopped waiting after ten minutes. Press Check again when you
          have signed in.
        </span>
      )}
      {!steps && (
        <span className="soft small">
          This opens {name}'s own sign-in. OmniForge never sees your login.
        </span>
      )}
      {error && (
        <span className="status bad small" role="alert">
          <span className="dot bad" />
          <span>{error}</span>
        </span>
      )}
    </div>
  );
}
