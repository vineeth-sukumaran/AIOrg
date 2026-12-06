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
| `cost` | What a session costs on each kind of account (subscription allowance, prepaid credits, billed per use, local), how each figure is known, and the rule that chooses the account and model for a seat: what is already paid for first, then per use within the customer's money budget. It also learns a subscription's size by setting tokens used against the percentage the tool reports, turns its fee into a price per token, and works out the plans to offer for the remaining work (as it is, or faster with a per-use service alongside). Not yet driven by the app. |
| `chat` | The conversation with the product owner. |
| `plan` | The plan the product owner drafts: features and acceptance examples with ids, rollout stages, rules and the industry proposal. Reads the product owner's answer, holds the customer's three approvals, and writes the record pages. |
| `repo` | Keeps records in the product's repository: makes the workspace a copy of it, commits exactly the record files with the customer's Git identity, and sends them with the customer's Git sign-in. |
| `time` | Writes times for records. |
| `rolecards` | The minimal starter role card. The real ones are not in this repository. |
| `interview` | The starter entrance test for the product owner's model: fixed tasks with known answers, scored by code. The real interview bank is not in this repository. |
| `frontier` | The search for the strongest model: a tested model searches the web for each maker's strongest model among those the tools offer, the engine keeps only models the tools really list, and the contenders answer one freshly written task that is marked with their names hidden. |
| `profile` | How to run a command-line tool the app has no built-in knowledge of: a tested model proposes it from the tool's help text, the engine refuses options that switch safety checks off, and the customer tests and accepts it. Run by `tools::other`. |
| `tools` | Finding vendor tools, and one connector per tool that runs sessions and asks the tool about its plan, models and limits. |
| `github` | Guides the customer to the product's repository: builds the link to GitHub's own "new repository" page, reads the address they paste, and checks that Git can reach it. Creates nothing and handles no login. |
| `store` | Saves each kind of data as one JSON file, replaced whole on every save. |
| `engine` | The entry point that ties these together. |

`work`, `scheduler` and `knowledge` are complete as models with tests but
not yet driven by the app. The app drives `seat` (the product owner, and
the seats it recruits when the plan is approved), `plan`, `repo` and change
requests; the rest waits for the build milestone.

## The plan and its records

The product owner drafts the plan in one read-only session and answers with
one JSON object, which `plan` checks and gives ids (`F-001`, `F-001-A1`). A
plan that cannot be checked is refused with the reason and the old plan
stays. Asking for changes makes a new version, which has to be approved
again. Ids last across versions: a feature keeps its id (the product owner
names it, or its name is unchanged), an example keeps its id while its
words are the same, and a number that was given out is never used again.

The customer approves three parts. With all three approved the engine
writes the records into the folder `product` of the workspace, commits only
those files and pushes. If the push fails, the plan stays approved and
committed on the PC, the customer sees Git's reason, and can send it again.
The first save also makes the product owner recruit the system architect
and a feature owner for each feature of the first stage, through the same
rule in `seat` that every recruitment goes through.

A seat does one thing at a time: while one of its sessions runs, the engine
refuses another, and the snapshot marks the seat as working. That marker is
kept in memory only. Events (drafted, approved, saved, recruited, failed)
go to an activity list the Organisation screen shows.

Test runs set `OMNIFORGE_TEST_REPOSITORY` to a repository in a folder, which
then stands in for the address from setup, so a test never writes to a real
repository.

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

## Tools known by name, and any other tool

The app has connectors for four tools. Every other command-line AI tool
comes in through a profile (`profile`, run by `tools::other`): on the first
setup step the customer gives the command, a model that has passed the
entrance test reads the tool's help text and proposes how to run it, the
app runs it once, and the customer accepts it. If no model has passed the
test yet, the first chosen and signed-in tool takes it then.

`tools::known` is a short table of tools the app knows by name: the maker,
the command, the npm package, and the tool's own sign-in and update
commands. It does not say how to run a tool; that is still read from the
help text on the customer's PC, because these tools change often. For a
known tool the app looks on the PC, and where it finds only the maker's
desktop program (by its name among the installed programs) it says that a
desktop app cannot be started and offers to install the command-line tool.
The windows it opens for install, sign-in and update are kept
(`Engine::known_window_open`), so the window sees when the customer closes
one and carries on: it looks for the tool again, or tests it again.

A prompt that a tool takes as an argument goes where the profile says
`{prompt}`, or after the tool's own arguments and before the ones that
choose a model. npm installs a tool behind a batch file on Windows, which
cannot take a long prompt as an argument; `process::direct_start` then
starts the script behind it with Node. A tool installed while the app is
open is found through the search path as Windows has it saved now
(`process::find_command`).

## Keeping the tools up to date

`tools::update` looks at every tool on the PC: the version it reports, the
newest version of the maker's package on npm (asked with the customer's own
npm: `npm view <package> version`), and how the tool is updated:

- a tool that npm installed is updated by npm (`npm install -g <package>@latest`);
- otherwise the tool's own command is used where its help lists one
  (`claude update`, `agy update`, `grok update`);
- a copy that came with another program and has no command of its own
  (Codex inside the Codex app) gets the maker's newest tool installed
  beside it with npm, and the app then uses the newer one;
- where none of these applies the app says so and offers no button.

Where the maker publishes no package (Antigravity) the newest version is
not known; the button then reads "Check for an update" and the tool checks
for itself. The update runs in a window the customer can watch. The window
is kept, so the app sees when it is closed and reads the version again.

The app's connectors were written against the versions named in their
modules. An update can change how a tool behaves; the entrance test and
the test message are the check that it still answers.

## Signing in

A tool can be installed and still signed out; each tool keeps its own
sign-in, separate from the vendor's desktop or editor apps. The first setup
step asks each installed tool, and for a signed-out one offers a button.
`tools::signin` then opens a terminal window that runs the tool's own
sign-in (`claude auth login --claudeai`, `codex login`, or `agy` itself).
The customer completes it there and in the browser. The app starts the
window and nothing more. After the button it asks the tool again every few
seconds for ten minutes, so the customer presses nothing else.
Setup does not finish while a chosen tool reports itself signed out.

The same button stands wherever the app says a tool is signed out: the
first step, the product owner step (a signed-out tool's models cannot be
chosen or compared), the last step's list of what is still needed, and the
product owner and plan screens. The app never sends the customer to a
terminal unless the window could not be opened.

## Model names and a tool that is too old

Claude Code does not list its models, so the customer types one. They may
type the maker's name ("Fable 5.2") where the tool takes its own spelling
(`claude-fable-5-2`). `tools::model_names` gives the spellings to try, the
typed one first, and the entrance test moves on to the next when the tool
says it does not know the name (`EngineError::UnknownModel`). The result
stands under the name the tool accepted, and the window puts that name in
the field.

A tool can also be too old for a model (`EngineError::ToolTooOld`, with the
tool's own sentence about the versions). The entrance test then offers a
button that runs the tool's own update in a window (`signin::open_update`,
`claude update`), watches the tool's version and tests again by itself once
it has changed.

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

## Services without a tool of their own

A service billed per use, a gateway or a model server on the PC has no
command-line agent. A tool that can talk to any such service carries it.
There are two such tools (`ToolId::CARRIERS`), so that services do not
depend on one maker: Codex and the open-source OpenCode. The customer
gives the service's address, its models and the name of the environment
variable that holds its key.

The service is described to the tool for the one session, so the
customer's own settings for that tool are not changed:

- **Codex:** on the command line (`-c model_provider=…`,
  `-c model_providers.<id>.base_url=…`, `-c model_providers.<id>.env_key=…`).
- **OpenCode:** in the environment variable `OPENCODE_CONFIG_CONTENT`, as a
  provider of the OpenAI-compatible kind with `apiKey` set to
  `{env:<variable>}`. The same settings switch commands off and allow file
  changes only in a writing session, because OpenCode has no sandbox.

The tool reads the key from the variable. The engine keeps and passes the
variable's name. It looks at whether the variable exists, never at its
value; the value is in the app's environment only because the tool
inherits it from there.

A service's model is kept wherever a model name is kept, as
`<service id>::<model>`; `Engine::reach` turns that into the model's own
name and the service's description when a session starts.

Checked on 6 December 2026. Codex 0.167 on Windows with a made-up service:
an unknown provider is refused by name, a missing variable is reported by
name, and with the variable set Codex tries the address. OpenCode 1.19.6
with the stand-in service `tests/e2e/fake-service.mjs`: the request arrives
with the key from the named variable and the answer and token counts are
read back, through the engine and through the app. Codex has not yet been
run against a service that answers (the stand-in speaks the chat format
only), and neither tool against a real service.

## What the tools allow when they may write

Checked by hand on Windows on 6 December 2026, in throwaway folders. The
seats that write code are not built yet; this is what they have to be built
on. Check again before relying on it: these tools change often.

- **Codex 0.167, `--sandbox workspace-write`.** Wrote files and ran
  commands inside the working folder without asking. A write to the parent
  folder and one to the home folder were refused ("access denied"). The
  network was not reachable. The Temp folder counts as writable. In a
  working folder under `AppData\Local` no command could start at all
  (Windows error 267).
- **Antigravity 1.5.25.** `--mode auto` is "not available for this account";
  `--mode accept-edits` is. Settings can be given for one session with
  `--settings`, without touching the customer's settings file. With
  `--sandbox` and `{"toolPermission":"proceed-in-sandbox","enableTerminalSandbox":true}`
  it wrote inside the working folder and ran a command, and refused a
  write outside. Allow rules (`permissions.allow`) had no effect in
  unattended runs, with either spelling tried. After any refused action
  the run ended with no result and exit code 0, although the tool's
  documentation says the run continues; the message on standard error
  names the permission. The connector reports that as a refusal by name.
- **Claude Code.** Not checked: it was signed out on that PC.

So a refusal looks different in every tool, and one of them ends the whole
run on it. A connector has to report what was refused in one common form.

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
| `interviews.json` | The latest entrance test result for each model. |
| `plan.json` | The plan as it stands, with the approvals and where it was saved. |
| `activity.json` | The latest events in the organisation. |

Agents work only in the workspace folder the customer chose. The product
owner reads it but may not change it.

## Milestones

1. **Foundation and setup** (done).
2. **Plan** (this version). The product owner turns the conversation into a
   feature rollout plan, acceptance examples and rules, kept in the GitHub
   repository. The customer approves the three. Industry profiles are a
   proposal by the product owner so far; curated profiles come from the
   product server.
3. **Build.** Work packages per component, sessions that write code,
   verification by the opposite seat, merge to the baseline.
4. **Hire and budget.** Interviews to find the cheapest model that passes
   each job, the model register, measured plan limits, and scheduling
   against the customer's reserve.
5. **Knowledge and product.** Shared knowledge claims, the product server,
   licences and signed installers.
