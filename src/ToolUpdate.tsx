import { useCallback, useEffect, useRef, useState } from "react";

import { api, errorText } from "./api";
import type { Update } from "./api";

const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

const WATCH_EVERY_MS = 2000;
const WATCH_FOR_MS = 15 * 60 * 1000;

/** The versions of the tools on this PC, asked once and again on request. */
export function useUpdates(): { updates: Update[] | null; refresh: () => Promise<void> } {
  const [updates, setUpdates] = useState<Update[] | null>(null);
  const refresh = useCallback(async () => {
    try {
      setUpdates(await (await api()).updates());
    } catch {
      setUpdates([]);
    }
  }, []);
  useEffect(() => {
    void refresh();
  }, [refresh]);
  return { updates, refresh };
}

/**
 * One tool's version: says when its maker has a newer one and updates the
 * tool with one button. The button runs the maker's own command in a
 * window; when the customer closes the window the version is checked again
 * without another click.
 */
export function ToolUpdate(props: {
  update: Update;
  /** Called when the update window was closed, to look at the tool again. */
  onDone: () => void | Promise<void>;
  /** Only speak up when there is something to do. */
  quiet?: boolean;
}) {
  const u = props.update;
  const [opened, setOpened] = useState<{ steps: string; at: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const done = useRef(props.onDone);
  done.current = props.onDone;

  useEffect(() => {
    if (!opened) return;
    let stopped = false;
    const timer = setInterval(() => {
      void (async () => {
        const open = await (await api()).updateWindowOpen(u.id);
        if (stopped || (open && Date.now() - opened.at < WATCH_FOR_MS)) return;
        stopped = true;
        clearInterval(timer);
        await done.current();
        setOpened(null);
      })().catch(() => undefined);
    }, WATCH_EVERY_MS);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, [opened, u.id]);

  const open = async () => {
    setError(null);
    try {
      const { steps } = await (await api()).openToolUpdate(u.id);
      setOpened({ steps, at: Date.now() });
    } catch (e) {
      setError(sentence(errorText(e)) + ".");
    }
  };

  const problem = error && (
    <span className="status bad small" role="alert">
      <span className="dot bad" />
      <span>{error}</span>
    </span>
  );

  if (opened) {
    return (
      <div className="stack tight" role="status">
        <span className="working small">
          <span className="dot" />
          Updating {u.name}. OmniForge checks the version by itself when you
          close the window.
        </span>
        <span className="small">{opened.steps}</span>
        <div className="row">
          <button className="btn" onClick={() => void open()}>
            Open the update for {u.name} again
          </button>
        </div>
        {problem}
      </div>
    );
  }

  // Beside the screens there is room for the fact and the button only;
  // what the button runs is shown where there is room, and as its hint.
  if (u.newer && props.quiet) {
    return u.command ? (
      <div className="stack tight">
        <span className="small">
          {u.name} {u.latest} is out. Yours is {u.installed}.
        </span>
        <button
          className="btn primary"
          title={`Runs in a window you can watch: ${u.command}`}
          onClick={() => void open()}
        >
          Update {u.name}
        </button>
        {problem}
      </div>
    ) : null;
  }

  if (u.newer) {
    return (
      <div className="stack tight">
        <span className="status small">
          <span className="dot busy" />
          <span>
            A newer {u.name} is out: {u.latest}. Yours is {u.installed}.
          </span>
        </span>
        {u.command ? (
          <>
            <div className="row">
              <button className="btn primary" onClick={() => void open()}>
                Update {u.name}
              </button>
            </div>
            <span className="soft small">
              {u.note ? `${u.note} ` : ""}The button runs this in a window you
              can watch: <code>{u.command}</code>
            </span>
          </>
        ) : (
          u.note && <span className="soft small">{u.note}</span>
        )}
        {problem}
      </div>
    );
  }

  if (props.quiet) return null;

  if (u.latest) {
    return <span className="soft small">This is the newest version.</span>;
  }
  if (u.command) {
    return (
      <div className="stack tight">
        <div className="row">
          <button className="btn quiet" onClick={() => void open()}>
            Check {u.name} for an update
          </button>
        </div>
        <span className="soft small">
          OmniForge cannot ask which version is the newest, so {u.name} checks
          for itself: <code>{u.command}</code>
        </span>
        {problem}
      </div>
    );
  }
  return u.note ? <span className="soft small">{u.note}</span> : null;
}
