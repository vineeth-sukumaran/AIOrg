import { api, TOOL_NAMES } from "../api";
import type { AppInfo, SetupState } from "../api";
import { toolAndModel } from "../format";

/** The setup choices at a glance, and facts about this install. */
export function Settings(props: {
  setup: SetupState;
  info: AppInfo | null;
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
                      `${TOOL_NAMES[p.tool]}${p.plan_name ? ` ${p.plan_name}` : ""}, up to ${p.share_percent}%`,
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
          AIOrg starts each vendor's own tool on this PC with the sign-in you
          already have there. It does not read, store or send your logins.
        </p>
      </section>
    </div>
  );
}
