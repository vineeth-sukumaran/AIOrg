import { useState } from "react";

import { api, errorText, TOOL_NAMES } from "../api";
import type { ToolId } from "../api";

/** Starts a sentence the engine wrote in lower case with a capital. */
const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/**
 * Shown for a tool that is installed but not signed in. Opens the tool's
 * own sign-in in a window; the customer signs in there, and AIOrg sees
 * nothing of it.
 */
export function SignInGuide(props: { tool: ToolId; onCheck: () => void }) {
  const name = TOOL_NAMES[props.tool];
  const [steps, setSteps] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);

  const open = async () => {
    setOpening(true);
    setError(null);
    try {
      setSteps((await (await api()).openSignIn(props.tool)).steps);
    } catch (e) {
      setError(sentence(errorText(e)));
    }
    setOpening(false);
  };

  return (
    <div className="stack tight" role="status">
      <span className="status bad">
        <span className="dot bad" />
        <span>Not signed in. AIOrg cannot use {name} until you sign in to it once.</span>
      </span>
      <div className="row">
        <button className="btn primary" disabled={opening} onClick={() => void open()}>
          Sign in to {name}
        </button>
        <button className="btn" onClick={props.onCheck}>
          Check again
        </button>
      </div>
      {steps ? (
        <span className="small">
          {steps} AIOrg checks again when you come back to this window.
        </span>
      ) : (
        <span className="soft small">
          This opens {name}'s own sign-in. AIOrg never sees your login.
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
