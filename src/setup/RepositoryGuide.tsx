import { useCallback, useEffect, useRef, useState } from "react";

import { api, errorText } from "../api";
import type { GitInfo, NewRepositoryLink, RepositoryCheck } from "../api";

const GET_GIT = "https://git-scm.com/downloads";
const GITHUB_SIGN_UP = "https://github.com/signup";
const GITHUB_HOME = "https://github.com/";

type Mode = "new" | "existing";

/**
 * Leads the customer to a repository for their product: create a new one
 * on GitHub's own page, or point at one they already have. The app only
 * opens the browser and checks the result; it creates nothing itself.
 */
export function RepositoryGuide(props: {
  repository: string | null;
  onChange: (address: string | null) => void;
}) {
  const [mode, setMode] = useState<Mode>(props.repository ? "existing" : "new");
  const [git, setGit] = useState<GitInfo | null>(null);
  const [product, setProduct] = useState("");
  const [link, setLink] = useState<NewRepositoryLink | null>(null);
  const [check, setCheck] = useState<RepositoryCheck | null>(null);
  const [checking, setChecking] = useState(false);
  /** Set when the browser could not be opened, so the address can be shown. */
  const [unopened, setUnopened] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const addressInput = useRef<HTMLInputElement>(null);

  const address = props.repository ?? "";

  const lookForGit = useCallback(async () => {
    try {
      setGit(await (await api()).gitInfo());
    } catch {
      setGit(null);
    }
  }, []);

  useEffect(() => {
    void lookForGit();
  }, [lookForGit]);

  const open = async (url: string) => {
    setUnopened(null);
    try {
      await (await api()).openExternal(url);
    } catch {
      setUnopened(url);
    }
  };

  const openGitHubToCreate = async () => {
    setError(null);
    try {
      const made = await (await api()).newRepositoryLink(product);
      setLink(made);
      await open(made.url);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const runCheck = async (value: string) => {
    if (!value.trim() || checking) return;
    setChecking(true);
    setCheck(null);
    try {
      const result = await (await api()).checkRepository(value);
      setCheck(result);
      // Keep the address in the one form the app stores.
      if (result.address) props.onChange(result.address);
    } catch (e) {
      setCheck({
        reachable: false,
        message: errorText(e),
        address: null,
        empty: false,
        problem: "Other",
      });
    }
    setChecking(false);
  };

  const addressField = (label: string, hint: React.ReactNode) => (
    <div className="field">
      <label htmlFor="repository">{label}</label>
      <div className="with-button">
        <input
          id="repository"
          ref={addressInput}
          className="input"
          placeholder={`https://github.com/your-name/${link?.name ?? "your-product"}`}
          value={address}
          onChange={(e) => {
            props.onChange(e.target.value || null);
            setCheck(null);
          }}
          onPaste={() => {
            // Check as soon as an address is pasted, once the field has it.
            setTimeout(() => void runCheck(addressInput.current?.value ?? ""), 0);
          }}
        />
        <button
          className="btn"
          disabled={checking || !address.trim()}
          onClick={() => void runCheck(address)}
        >
          {checking ? "Checking" : "Check"}
        </button>
      </div>
      <span className="hint">{hint}</span>
      {checking && (
        <span className="working" role="status">
          <span className="dot" />
          Checking. If Git opens a sign-in window, complete it.
        </span>
      )}
      {check && <CheckResult check={check} mode={mode} onGetGit={() => void open(GET_GIT)} />}
    </div>
  );

  return (
    <div className="stack">
      <p className="soft">
        OmniForge keeps everything the agents produce in a private repository on
        GitHub, a website that stores a project's files and their history. A
        free account is enough.
      </p>

      {git && !git.installed && (
        <div className="problem" role="status">
          <strong>Git is not installed on this PC.</strong> OmniForge uses it to
          reach GitHub. Install it with the default choices, then look again.
          <div className="row" style={{ marginTop: 8 }}>
            <button className="btn" onClick={() => void open(GET_GIT)}>
              Get Git
            </button>
            <button className="btn" onClick={() => void lookForGit()}>
              Look again
            </button>
          </div>
        </div>
      )}

      <fieldset className="stack tight plain">
        <legend className="label">Where should your product be kept?</legend>
        <label className="radio-card">
          <input
            type="radio"
            name="repository-mode"
            checked={mode === "new"}
            onChange={() => setMode("new")}
          />
          <span>
            <strong>Create a new repository</strong>
            <br />
            <span className="soft small">For a product you are starting now.</span>
          </span>
        </label>
        <label className="radio-card">
          <input
            type="radio"
            name="repository-mode"
            checked={mode === "existing"}
            onChange={() => setMode("existing")}
          />
          <span>
            <strong>Use one I already have</strong>
            <br />
            <span className="soft small">
              For a product that already has a repository on GitHub.
            </span>
          </span>
        </label>
      </fieldset>

      {mode === "new" ? (
        <ol className="guide">
          <li>
            <div className="field">
              <label htmlFor="product-name">Name your product</label>
              <input
                id="product-name"
                className="input"
                style={{ maxWidth: 360 }}
                placeholder="For example notes-app"
                value={product}
                onChange={(e) => setProduct(e.target.value)}
              />
            </div>
          </li>
          <li>
            <div className="field">
              <span className="label">Create it on GitHub</span>
              <div>
                <button
                  className="btn primary"
                  disabled={!product.trim()}
                  onClick={() => void openGitHubToCreate()}
                >
                  Open GitHub
                </button>
              </div>
              <span className="hint">
                GitHub opens in your browser with the name filled in and set to
                private. It may first ask you to sign in or to confirm a
                security setting. After that, press "Create repository", then
                come back here.
              </span>
              {link && !unopened && (
                <span className="status small" role="status">
                  <span className="dot on" />
                  GitHub was opened to create {link.name}.
                </span>
              )}
              <span className="hint">
                No GitHub account yet?{" "}
                <button
                  className="btn quiet inline"
                  onClick={() => void open(GITHUB_SIGN_UP)}
                >
                  Create a free account
                </button>
              </span>
            </div>
          </li>
          <li>
            {addressField(
              "Paste its address",
              "Copy it from the address bar of your browser once the repository exists.",
            )}
          </li>
        </ol>
      ) : (
        addressField(
          "Address of the repository",
          <>
            Open the repository on GitHub and copy the address from your
            browser.{" "}
            <button className="btn quiet inline" onClick={() => void open(GITHUB_HOME)}>
              Open GitHub
            </button>
          </>,
        )
      )}

      {unopened && (
        <p className="problem" role="alert">
          The browser could not be opened. Open this address yourself:{" "}
          <code style={{ userSelect: "all" }}>{unopened}</code>
        </p>
      )}
      {error && (
        <p className="status bad" role="alert">
          <span className="dot bad" />
          <span>{error}</span>
        </p>
      )}
    </div>
  );
}

function CheckResult(props: {
  check: RepositoryCheck;
  mode: Mode;
  onGetGit: () => void;
}) {
  const { check } = props;
  if (check.reachable)
    return (
      <span className="status" role="status">
        <span className="dot ok" />
        <span>{check.message}</span>
      </span>
    );
  return (
    <div className="stack tight" role="status">
      <span className="status bad">
        <span className="dot bad" />
        <span>{check.message}</span>
      </span>
      {check.problem === "NotFound" && props.mode === "new" && (
        <span className="soft small">
          If you have not pressed "Create repository" on GitHub yet, do that
          first, then check again.
        </span>
      )}
      {check.problem === "GitMissing" && (
        <div>
          <button className="btn" onClick={props.onGetGit}>
            Get Git
          </button>
        </div>
      )}
    </div>
  );
}
