# Working on AIOrg

Rules for anyone, human or AI agent, who changes this repository.

## What this is

AIOrg is a desktop app (Windows and Linux) that runs an organisation of AI
agents on the customer's own AI subscriptions, working along a V-model.
The product is closed source and will be sold. Read `README.md` for what is
built and `docs/ARCHITECTURE.md` for how it fits together.

## Rules that must not be broken

1. **Confidential.** This repository is private. Never publish code, role
   cards, interview material or design notes from it, and never copy them
   into a public issue, gist, package or forum post.
2. **The secret logic does not live here.** Full role cards, the interview
   bank, the model register and the logic that generates them belong on the
   product server (a later milestone). The app holds only the minimal
   starter card in `crates/engine/src/rolecards.rs`. Do not add the real
   ones to this repository or to the installed app.
3. **Vendor tools only, unmodified, with the customer's own sign-in.** The
   app starts the official command-line tool the customer installed. It must
   never read, store, copy, ask for or forward a login, token or API key,
   and never talk to a vendor service directly. No API-key billing and no
   API fallback. For Claude Code, never pass `--bare`: it ignores the
   subscription sign-in.
4. **No vendor names in the product name or logo.** The app may say it runs
   Claude Code or Codex.
5. **No industry standard in the product.** The product is for any software,
   so the app, its screens and its data use plain level names ("System
   requirements", "Design and code") and never a standard's name or codes.
   A product that must meet a standard maps these levels onto it in its own
   evidence.
6. **Say what is not built.** Where the UI shows something this version
   cannot do yet, it says so in plain words (the `.later` notices). Remove
   a notice in the same change that builds the feature. Never show sample
   or estimated numbers as if they were measured.

## Layout

| Path | What it holds |
| --- | --- |
| `crates/engine` | All behaviour, as a plain Rust library with no UI. Tested on its own. |
| `crates/engine/src/tools` | Finding vendor tools and running one session through them. |
| `src-tauri` | The desktop shell. Thin: each command passes one call to the engine. |
| `src` | The window (React and TypeScript). |
| `src/api/types.ts` | The data shapes shared with the engine. Must match the Rust types. |
| `src/api/preview.ts` | Sample data for `npm run dev` in a browser. Never used by the app. |
| `tests/e2e/cdp.mjs` | Drives the real app on Windows against the real tools. Its header says how. |
| `.github/workflows` | `ci.yml` checks every push; `release.yml` builds installers. |

## Conventions

- Behaviour goes in the engine with a unit test. The shell and the window
  stay thin.
- Rules of the method (who recruits whom, how a claim gains trust, what may
  run in parallel) are enforced in engine code, not left to prompts.
- When a Rust type that crosses to the window changes, change
  `src/api/types.ts` and `src/api/preview.ts` in the same commit.
- A new vendor tool gets a module in `crates/engine/src/tools` that
  implements `Connector`, with tests for its arguments and its output
  parser. Check the vendor's current documentation first; these tools
  change often.
- Long texts (prompts, role cards) reach vendor tools through standard
  input or a file, never as a command-line argument. Windows quoting is not
  reliable for long text.
- A test run never writes to a real repository. Approving a plan commits
  records and pushes them, so every run that does it sets
  `AIORG_TEST_REPOSITORY` to a repository in a folder.
- UI copy is plain and written for the customer: sentence case, no jargon,
  buttons say what they do.
- Do not add `rust-version` to the Cargo manifests. With resolver 3 it makes
  Cargo pick older Tauri crates that no longer match the npm packages, and
  the build stops.

## Before every commit

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p aiorg-engine
npm run build
npm test
```

`cargo clippy --workspace` compiles the app shell, which needs the UI built
once (`npm run build`) and, on Linux, the Tauri system libraries listed in
`README.md`.

## Releasing

1. Set the new version in `package.json` and in `[workspace.package]` in
   `Cargo.toml`. Run `npm install` and `cargo check` so both lock files
   follow. Commit to `main`.
2. Push `main` to the `release` branch: `git push origin main:release`.
   The Release workflow can also be started by hand from the Actions tab.
3. The workflow builds the installers and attaches them to a draft release
   tagged `v<version>`. Check them, then publish the draft.

Use a new version for every release; building the same version twice
uploads to the same draft.

Keep the Tauri npm packages and Rust crates on the same minor version. Update
them together (`npm update` and `cargo update`) and commit both lock files.
