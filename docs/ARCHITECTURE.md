# Architecture

## The parts

```text
 window (React)  ──commands──▶  shell (Tauri)  ──calls──▶  engine (Rust library)
   src/                           src-tauri/                 crates/engine/
                                                                │
                                              starts, with the customer's sign-in
                                                                ▼
                                                 vendor tools on the PC
                                                 (claude, codex, git)
```

- **Engine.** Everything the product does. A plain Rust library with no UI
  and no network code of its own. `Engine` in `engine.rs` is the single
  entry point.
- **Shell.** Opens the window, creates the engine with the app's data
  folder, and exposes one command per engine call. Long calls run off the
  window's thread.
- **Window.** Screens only. It asks the engine through `src/api`, which has
  one typed function per command.

A product server will later hold the confidential logic (role cards, the
interview bank, the model register, licences). It does not exist yet and
nothing in this repository depends on it.

## The engine's modules

| Module | Holds |
| --- | --- |
| `lifecycle` | The V as data: the levels of work by plain name, their side, their scope, and which level verifies which. It names no industry standard. |
| `seat` | Roles, seats and the organisation. Enforces who may recruit whom. |
| `work` | Change requests and work packages, with the allowed status changes. |
| `scheduler` | Which queued work packages may start: parallel across components, queued within one. |
| `knowledge` | Knowledge claims and the trust ladder, with recall when a claim is withdrawn. |
| `setup` | The customer's setup choices and what is still missing. |
| `budget` | A record of what each session used. |
| `chat` | The conversation with the product owner. |
| `rolecards` | The minimal starter role card. The real ones are not in this repository. |
| `tools` | Finding vendor tools, and one connector per tool that runs sessions and asks the tool about its plan, models and limits. |
| `github` | Guides the customer to the product's repository: builds the link to GitHub's own "new repository" page, reads the address they paste, and checks that Git can reach it. Creates nothing and handles no login. |
| `store` | Saves each kind of data as one JSON file, replaced whole on every save. |
| `engine` | The entry point that ties these together. |

`seat`, `work`, `scheduler` and `knowledge` are complete as models with
tests. Version 0.1 only drives `seat` (the product owner) and change
requests from the app; the rest waits for the planning and build
milestones.

## How a session runs

One session is one run of a vendor tool for one task.

1. The engine builds a `SessionRequest`: prompt, role card, working folder,
   model, whether files may be changed, and a time limit.
2. The connector for the tool turns it into a command line. The prompt goes
   in on standard input.
   - Claude Code: `claude -p --output-format json`, the role card through
     `--append-system-prompt-file`, and `--permission-mode acceptEdits` only
     when the session may change files.
   - Codex: `codex exec --json --skip-git-repo-check -C <folder>`, the role
     card placed before the prompt, and `--sandbox workspace-write` only
     when the session may change files.
   - Antigravity: `agy --input-format stream-json --output-format
     stream-json`, the prompt sent as one JSON message, the role card placed
     before the prompt, `--mode plan` for sessions that may not change files
     and `--mode auto` for those that may.
3. `tools::process` starts the program, enforces the time limit and stops
   the program together with everything it started if the limit is reached.
4. The connector reads the tool's output into a `SessionResult`: the text,
   the session id, the tokens used.
5. The engine records the usage.

Every session starts fresh. What a seat should remember travels in the
prompt, which is why the product owner chat sends the recent conversation
with each message.

The app never sees a login. The vendor tool uses the sign-in the customer
already saved on the PC.

## Finding the tools

Vendors often install their tool without adding it to the PATH, so
`tools::find` looks on the PATH first and then in the places they use:
`~/.local/bin` for Claude Code, the Antigravity app's `~/.gemini/bin` for
`agy`, and for Codex the copies kept by the Codex app and by the ChatGPT
extension of VS Code and similar editors, whichever was updated last. The
setup screen says where each tool was found.

## Signing in

A tool can be installed and still signed out; each tool keeps its own
sign-in, separate from the vendor's desktop or editor apps. The first setup
step asks each installed tool, and for a signed-out one offers a button.
`tools::signin` then opens a terminal window that runs the tool's own
sign-in (`claude auth login --claudeai`, `codex login`, or `agy` itself).
The customer completes it there and in the browser. The app starts the
window and nothing more, and asks the tool again when the customer returns.
Setup does not finish while a chosen tool reports itself signed out.

## What the tools report

Nothing about a plan is typed in or fixed in the app. `Connector::discover`
asks the tool itself, without running a session:

| Tool | Asked through | Reports |
| --- | --- | --- |
| Antigravity | `agy models`, `agy usage --json` | Models, and what is left of each limit with its reset time. |
| Codex | `codex app-server` (the interface its own apps use) | Plan, limits, prepaid credits, models with descriptions. |
| Claude Code | `claude auth status` | Sign-in and plan. It has no command for models or limits. |

What a tool does not report is listed as not reported, never guessed. The
answers of `codex app-server` and `claude auth status` include the account's
e-mail address; the app does not read it.

## Data on the PC

The engine keeps its data in the app's data folder (shown under Settings):

| File | Holds |
| --- | --- |
| `setup.json` | Setup choices. |
| `org.json` | Seats. |
| `backlog.json` | Change requests and work packages. |
| `chat.json` | The product owner conversation. |
| `usage.json` | What each session used. |
| `discovery.json` | What each tool last reported about itself. |

Agents work only in the workspace folder the customer chose. The product
owner reads it but may not change it.

## Milestones

1. **Foundation and setup** (this version).
2. **Plan.** The product owner turns the conversation into a feature rollout
   plan, acceptance examples and rules, kept in the GitHub repository. The
   customer approves the three.
3. **Build.** Work packages per component, sessions that write code,
   verification by the opposite seat, merge to the baseline.
4. **Hire and budget.** Interviews to find the cheapest model that passes
   each job, the model register, measured plan limits, and scheduling
   against the customer's reserve.
5. **Knowledge and product.** Shared knowledge claims, the product server,
   licences and signed installers.
