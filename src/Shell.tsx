import { useCallback, useEffect, useState } from "react";

import { api, errorText } from "./api";
import type { AppInfo, SetupState, Snapshot } from "./api";
import { repoName, toolAndModel } from "./format";
import { Mark } from "./Mark";
import { ToolUpdate, useUpdates } from "./ToolUpdate";
import { Changes } from "./screens/Changes";
import { Organisation } from "./screens/Organisation";
import { OwnerChat } from "./screens/OwnerChat";
import { Plan } from "./screens/Plan";
import { Progress } from "./screens/Progress";
import { Settings } from "./screens/Settings";

const SCREENS = [
  { id: "owner", name: "Product owner" },
  { id: "plan", name: "Plan" },
  { id: "progress", name: "Progress" },
  { id: "organisation", name: "Organisation" },
  { id: "changes", name: "Change requests" },
  { id: "settings", name: "Settings" },
] as const;

type ScreenId = (typeof SCREENS)[number]["id"];

/** The app after setup: navigation, the current screen, and the title block. */
export function Shell(props: { setup: SetupState; onChangeSetup: () => void }) {
  const [screen, setScreen] = useState<ScreenId>("owner");
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setSnapshot(await (await api()).snapshot());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    // Keep the view live: who is working and what was recruited changes
    // while the customer watches.
    const timer = window.setInterval(() => void refresh(), 2000);
    return () => window.clearInterval(timer);
  }, [refresh, screen]);

  useEffect(() => {
    void api()
      .then((a) => a.appInfo())
      .then(setInfo)
      .catch(() => setInfo(null));
  }, []);

  const owner = props.setup.product_owner;
  /** What the product owner seat is doing right now, if anything. */
  const ownerWork =
    snapshot?.seats.find((s) => s.role === "ProductOwner")?.working_on ?? null;

  const { updates, refresh: refreshUpdates } = useUpdates();

  let body;
  if (screen === "owner") {
    body = (
      <OwnerChat owner={owner} working={ownerWork} onAnswered={() => void refresh()} />
    );
  } else if (screen === "plan") {
    body = <Plan owner={owner} snapshot={snapshot} onChanged={() => void refresh()} />;
  } else if (error) {
    body = (
      <div className="page">
        <p className="status bad" role="alert">
          {error}
        </p>
        <div>
          <button className="btn" onClick={() => void refresh()}>
            Try again
          </button>
        </div>
      </div>
    );
  } else if (!snapshot) {
    body = (
      <div className="page soft" role="status">
        Loading
      </div>
    );
  } else if (screen === "progress") {
    body = <Progress snapshot={snapshot} onChanged={() => void refresh()} />;
  } else if (screen === "organisation") {
    body = <Organisation snapshot={snapshot} />;
  } else if (screen === "changes") {
    body = <Changes snapshot={snapshot} onAdded={() => void refresh()} />;
  } else {
    body = (
      <Settings
        setup={props.setup}
        info={info}
        updates={updates}
        onUpdated={refreshUpdates}
        onChangeSetup={props.onChangeSetup}
      />
    );
  }

  return (
    <div className="frame">
      <aside className="rail">
        <div className="wordmark">
          <Mark />
          OMNIFORGE
        </div>
        <nav className="nav" aria-label="Screens">
          {SCREENS.map((s) => (
            <button
              key={s.id}
              aria-current={s.id === screen ? "page" : undefined}
              onClick={() => setScreen(s.id)}
            >
              {s.name}
            </button>
          ))}
        </nav>
        {(updates ?? [])
          .filter((u) => u.newer && u.command)
          .map((u) => (
            <div className="rail-notice" key={u.id}>
              <ToolUpdate update={u} onDone={refreshUpdates} quiet />
            </div>
          ))}
      </aside>

      <main className={`main ${screen === "owner" ? "fill" : ""}`}>{body}</main>

      <footer className="titleblock">
        <div>
          <dl>
            <dt>Repository</dt>
            <dd title={props.setup.repository ?? ""}>
              {repoName(props.setup.repository)}
            </dd>
          </dl>
        </div>
        <div>
          <dl>
            <dt>Workspace</dt>
            <dd title={props.setup.workspace ?? ""}>
              {props.setup.workspace ?? "Not set"}
            </dd>
          </dl>
        </div>
        <div>
          <dl>
            <dt>Product owner</dt>
            <dd>{toolAndModel(owner?.tool ?? null, owner?.model ?? null)}</dd>
          </dl>
        </div>
        <div>
          <dl>
            <dt>Version</dt>
            <dd>{info?.version ?? ""}</dd>
          </dl>
        </div>
      </footer>
    </div>
  );
}
