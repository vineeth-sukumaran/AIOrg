import { api, TOOL_NAMES } from "../api";
import type { AppInfo, SetupState, Update } from "../api";
import { toolAndModel } from "../format";
import { ToolUpdate } from "../ToolUpdate";

/** The setup choices at a glance, and facts about this install. */
export function Settings(props: {
  setup: SetupState;
  info: AppInfo | null;
  /** The versions of the tools on this PC; null while they are asked. */
  updates: Update[] | null;
  onUpdated: () => Promise<void>;
  onChangeSetup: () => void;
}) {
  const { setup, info } = props;
  const chosen = setup.plans.filter((p) => p.enabled);
  const owner = setup.product_owner;

  return (
    <div className="page">
      <header className="page-head">
        <h1>Settings</h1>
      </header>

      <section className="stack">
        <div className="row spread">
          <h2>Setup</h2>
          <button className="btn" onClick={props.onChangeSetup}>
            Change setup
          </button>
        </div>
        <table className="ledger">
          <tbody>
            <tr>
              <th scope="row">Subscriptions</th>
              <td>
                {chosen
                  .map(
                    (p) =>
                      `${TOOL_NAMES[p.tool]}, up to ${p.share_percent}%`,
                  )
                  .join("; ") || "None"}
              </td>
            </tr>
            <tr>
              <th scope="row">Product owner</th>
              <td>{toolAndModel(owner?.tool ?? null, owner?.model ?? null)}</td>
            </tr>
            <tr>
              <th scope="row">GitHub repository</th>
              <td>
                {setup.repository ? (
                  <button
                    className="btn quiet"
                    style={{ padding: 0 }}
                    onClick={() =>
                      void api().then((a) => a.openExternal(setup.repository ?? ""))
                    }
                  >
                    {setup.repository}
                  </button>
                ) : (
                  "Not set"
                )}
              </td>
            </tr>
            <tr>
              <th scope="row">Workspace folder</th>
              <td>{setup.workspace ?? "Not set"}</td>
            </tr>
          </tbody>
        </table>
      </section>

      <section className="stack">
        <div className="row spread">
          <h2>Your tools</h2>
          <button className="btn" onClick={() => void props.onUpdated()}>
            Check for updates
          </button>
        </div>
        {props.updates === null ? (
          <p className="soft" role="status">
            Checking each tool's version
          </p>
        ) : (
          <table className="ledger">
            <tbody>
              {props.updates.map((u) => (
                <tr key={u.id}>
                  <th scope="row">{u.name}</th>
                  <td>
                    <div className="stack tight">
                      <span>{u.installed ? `Version ${u.installed}` : "Version not reported"}</span>
                      <ToolUpdate update={u} onDone={props.onUpdated} />
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section className="stack">
        <h2>This install</h2>
        <table className="ledger">
          <tbody>
            <tr>
              <th scope="row">Version</th>
              <td>{info?.version ?? ""}</td>
            </tr>
            <tr>
              <th scope="row">Data folder</th>
              <td>{info?.data_dir ?? ""}</td>
            </tr>
          </tbody>
        </table>
        <p className="soft">
          OmniForge starts each vendor's own tool on this PC with the sign-in you
          already have there. It does not read, store or send your logins.
        </p>
      </section>
    </div>
  );
}
