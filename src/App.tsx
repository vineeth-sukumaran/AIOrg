import { useCallback, useEffect, useState } from "react";

import { api, errorText, inApp } from "./api";
import type { SetupView } from "./api";
import { SetupFlow } from "./setup/SetupFlow";
import { Shell } from "./Shell";

export default function App() {
  const [view, setView] = useState<SetupView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [changingSetup, setChangingSetup] = useState(false);

  const load = useCallback(async () => {
    setError(null);
    try {
      setView(await (await api()).loadSetup());
    } catch (e) {
      setError(errorText(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  let body;
  if (error) {
    body = (
      <div className="center">
        <div className="stack">
          <h2>OmniForge could not read its saved data</h2>
          <p>{error}</p>
          <div>
            <button className="btn primary" onClick={() => void load()}>
              Try again
            </button>
          </div>
        </div>
      </div>
    );
  } else if (!view) {
    body = (
      <div className="center soft" role="status">
        Starting
      </div>
    );
  } else if (!view.state.completed || changingSetup) {
    body = (
      <SetupFlow
        initial={view}
        onFinished={(next) => {
          setView(next);
          setChangingSetup(false);
        }}
        onCancel={
          view.state.completed
            ? () => {
                setChangingSetup(false);
                void load();
              }
            : undefined
        }
      />
    );
  } else {
    body = (
      <Shell setup={view.state} onChangeSetup={() => setChangingSetup(true)} />
    );
  }

  if (inApp) return body;
  return (
    <div style={{ height: "100%", display: "flex", flexDirection: "column" }}>
      <div className="preview-banner">
        Browser preview with sample data. Nothing here reaches your tools or
        subscriptions.
      </div>
      <div style={{ flex: "1 1 auto", minHeight: 0 }}>{body}</div>
    </div>
  );
}
