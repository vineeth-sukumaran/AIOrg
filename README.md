# OmniForge

*Anything imaginable. Everything buildable. The universal creation engine.*

A desktop app for Windows and Linux that runs an organisation of AI agents on
your own AI subscriptions. You talk to one agent, the product owner. It plans
the product and recruits the rest of the organisation, which works along the
V-model: what is defined at each level on the way down is verified by
the matching level on the way up. The level names are plain and belong to no
industry's standard.

Private and proprietary. See `LICENSE`.

## What version 0.8 does

- Installs as a normal desktop app on Windows and Linux.
- Setup in four steps:
  1. **Connect.** Finds Claude Code, Codex and Antigravity on the PC, on
     the PATH or where their apps and editor extensions keep them. You
     choose which subscriptions to use and a folder on the PC. A tool that
     is installed but signed out gets a button that opens the tool's own
     sign-in, wherever the app says so; the app never sees the login and
     notices by itself when you have signed in. For the
     product's repository the app guides you: it opens GitHub's own page
     with the name filled in to create a private one, or takes the address
     of one you have, then checks that Git can reach it.
     A model service with no tool of its own (billed for what is used, a
     gateway, a model server on the PC) can be added by its address, the
     name of the variable that holds its key, and its models. Well-known
     services are filled in from a list. Two tools can reach a service,
     Codex and the open-source OpenCode, so that services do not depend on
     one tool. The key stays in its variable; the app keeps only the
     variable's name. Each model can be sent a test message through either
     tool. A missing tool has an Install button that runs its maker's own
     command in a window, and a missing key has a button that opens a
     window to enter it (Windows; on Linux the app says how to set it).
     For every tool it finds, the app asks which version is the newest
     its maker publishes. Where yours is older it says so, on this step, in
     Settings and beside the screens, with one button that runs the maker's
     own update in a window and then checks the version again.
     Any other AI tool that runs from a command line is added on the same
     step by its command: a model you have connected reads the tool's own
     help text and proposes how to run it, the app runs it once, and you
     accept it. A few tools are known by name (Grok Build so far): the app
     looks for them, tells the maker's desktop app apart from the
     command-line tool, and has buttons that install, sign in to and
     update the tool with the maker's own commands.
  2. **Discover.** Asks each chosen tool about itself and shows what it
     reports: whether it is signed in, your plan, its models, how much of
     the plan is left and any prepaid credits. Nothing is typed in, and
     asking uses none of your plan. A test message is optional.
  3. **Product owner.** You choose the tool and model for the product owner.
     The model then takes a short entrance test that the app sets and
     scores itself; setup cannot finish without a pass. The test turns away
     models that cannot follow a strict form or keep to what was asked.
     Where a tool does not list its models you type the model's name as
     its maker writes it, and the test finds the name the tool accepts. A
     tool that is too old for the model gets a button that runs its own
     update; the model is then tested again without another click.
     The chosen model can then search the web for each maker's strongest
     model among those your tools offer and compare them blind: they
     answer one task, and the answers are marked without the marker
     knowing whose they are. You see the sources and the marks and choose.
  4. **Reserve.** You set how much of each subscription OmniForge may use.
- A conversation with the product owner, run through Claude Code, Codex or
  Antigravity with your own sign-in.
- **The plan.** The product owner turns the conversation into features,
  acceptance examples you can check, the order to build in, and rules. It
  also proposes the product's industry and what that adds: standards that
  may apply, extra roles, extra records. You approve three parts (examples,
  rollout order, rules and industry) or ask for changes and get a new
  version.
- **Records in your repository.** The approved plan is committed to the
  folder `product` of your repository with your own Git identity and sent
  to GitHub with your own Git sign-in: features and examples with ids, the
  rollout order, the rules, the conversation, and what you approved and
  when.
- **A live organisation.** When you approve the plan, the product owner
  recruits the system architect and a feature owner for each feature of the
  first stage. The Organisation screen draws the seats by who recruited
  whom, marks the seat that is working right now, and lists what happened.
- Change requests are recorded as backlog or immediate.
- A progress screen showing the V, the seats, what is left on each plan as
  the tool reports it, and what OmniForge itself has used.

## What is not built yet

Each of these is modelled and tested in the engine but not yet driven by the
app. The app says so on the screens concerned.

- Recruiting seats by interview, and the register of which model fits which
  job. Recruited seats have no model and no work yet.
- More for tools added through a profile: they run read-only in the app's
  own folder, their use is not counted, and the app does not yet check
  that they leave files alone.
- Choosing per seat by cost. The cost rule is in the engine; the costs are
  not yet shown or used, and what a session through a service used is
  still counted under Codex.
- A larger sample for the strongest-model comparison (it is one task and
  one marker), and cost as part of the choice.
- Acting on the industry proposal: the extra roles and extra records are
  written down but not recruited or produced. The proposal comes from the
  product owner's model, not from someone who knows the standard, and the
  records do not certify anything by themselves.
- Running work packages: sessions that write code, verification, merging to
  the baseline on GitHub.
- Knowledge claims shared between seats.
- Holding work back at your reserve, and measuring what is left for tools
  that do not report it (Claude Code reports its sign-in and plan only).
- The product server (role cards, interviews, licence) and signed installers.

## Install

Download the installer for your system from the repository's Releases page.

- Windows: the `.exe` setup or the `.msi`. The installers are not signed
  yet, so Windows shows a SmartScreen warning before running them.
- Linux: `.deb`, `.rpm` or `.AppImage`.

To reach services without a tool of their own, install Codex or OpenCode
(`npm install -g opencode-ai`; it needs no account).

OmniForge needs at least one of these installed and signed in on the PC:
Claude Code (`claude`), Codex (`codex`, or the Codex app or ChatGPT editor
extension, which include it) or Antigravity (`agy`, which the Antigravity app
installs).
Gemini models are reached through Antigravity. It also needs `git`, signed in
to GitHub.

## Develop

You need Rust (stable), Node.js 22 or newer and, on Linux, the Tauri system
libraries:

```sh
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential libxdo-dev \
  libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

On Windows you need the Microsoft C++ Build Tools and WebView2 (already part
of Windows 10 and 11).

```sh
npm install          # once
npm run tauri dev    # run the app with live reload
npm run dev          # the window alone, in a browser, with sample data
cargo test -p omniforge-engine
npm run tauri build  # build the installer for the system you are on
```

`npm run dev` accepts `?stage=ready` in the address to skip setup.

## Release

Push `main` to the `release` branch (`git push origin main:release`), or
start the Release workflow by hand from the Actions tab. GitHub Actions
builds the Windows and Linux installers and attaches them to a draft release.
Details are in `AGENTS.md`.

## Where things are

- `crates/engine` holds all behaviour and its tests.
- `src-tauri` is the desktop shell.
- `src` is the window.
- `docs/ARCHITECTURE.md` explains how the parts fit together.
- `AGENTS.md` has the rules for changing this repository.
