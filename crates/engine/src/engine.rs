//! The one entry point the desktop app talks to.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::budget::UsageLedger;
use crate::chat::{Chat, ChatTurn};
use crate::error::{EngineError, Result};
use crate::github::{self, GitInfo, NewRepositoryLink, RepositoryCheck};
use crate::lifecycle::{Process, Scope, Side};
use crate::rolecards;
use crate::seat::{Org, Role, Seat, SeatState};
use crate::setup::SetupState;
use crate::store::Store;
use crate::tools::{self, Connector, Discovery, SessionRequest, SignIn, ToolId, ToolInfo, Usage};
use crate::work::{Backlog, ChangeRequest, Urgency, WorkStatus};

const SETUP: &str = "setup";
const ORG: &str = "org";
const BACKLOG: &str = "backlog";
const CHAT: &str = "chat";
const USAGE: &str = "usage";
const DISCOVERY: &str = "discovery";

/// How many earlier turns travel with each product owner session.
const CHAT_CONTEXT_TURNS: usize = 30;
const PROBE_TIMEOUT: Duration = Duration::from_secs(180);
const CHAT_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const PROBE_PROMPT: &str = "Reply with the single word READY and nothing else.";

type ConnectorFactory = dyn Fn(ToolId) -> Result<Box<dyn Connector>> + Send + Sync;

pub struct Engine {
    store: Store,
    connectors: Box<ConnectorFactory>,
    /// Held while data is read, changed and saved, so two commands cannot
    /// overwrite each other. Never held while a vendor tool runs.
    write: Mutex<()>,
}

/// The result of sending one short test message through a tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeResult {
    pub tool: ToolId,
    pub answered: bool,
    /// The tool's reply, or why it did not answer.
    pub message: String,
    /// The model that answered, when the tool reports it.
    pub model: Option<String>,
    pub usage: Usage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupView {
    pub state: SetupState,
    /// What still stops setup from finishing. Empty when ready.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatView {
    pub id: String,
    pub role: Role,
    pub role_title: String,
    /// The levels of work this seat performs, by their shown names.
    pub work: Vec<String>,
    pub scope: String,
    pub state: SeatState,
    pub standing: bool,
    pub tool: Option<ToolId>,
    pub model: Option<String>,
}

/// One process of the V with what is happening in it right now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessView {
    /// A short fixed name for the level. Never shown.
    pub key: String,
    pub title: String,
    pub side: Side,
    pub scope: Scope,
    pub role_title: String,
    pub verified_by: Option<String>,
    pub active_seats: usize,
    pub queued: usize,
    pub in_progress: usize,
    pub done: usize,
    pub failed: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkCounts {
    pub queued: usize,
    pub running: usize,
    pub verifying: usize,
    pub merged: usize,
    pub failed: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolUsageView {
    pub tool: ToolId,
    pub name: String,
    pub share_percent: u8,
    pub preferred: bool,
    pub sessions: u64,
    pub usage: Usage,
    /// What the tool last reported about itself: plan, models, limits.
    pub discovery: Option<Discovery>,
}

/// Everything the dashboard shows, in one read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub setup_completed: bool,
    pub repository: Option<String>,
    pub workspace: Option<String>,
    pub seats: Vec<SeatView>,
    pub processes: Vec<ProcessView>,
    pub work: WorkCounts,
    pub change_requests: Vec<ChangeRequest>,
    pub usage: Vec<ToolUsageView>,
}

impl Engine {
    /// Opens the engine with its data in `data_dir`, using the vendor tools
    /// installed on this PC.
    pub fn open(data_dir: impl Into<PathBuf>) -> Result<Engine> {
        Engine::with_connectors(data_dir, Box::new(tools::connector))
    }

    /// Opens the engine with a custom source of connectors. Used by tests.
    pub fn with_connectors(
        data_dir: impl Into<PathBuf>,
        connectors: Box<ConnectorFactory>,
    ) -> Result<Engine> {
        Ok(Engine {
            store: Store::open(data_dir)?,
            connectors,
            write: Mutex::new(()),
        })
    }

    /// The folder this engine keeps its data in.
    pub fn data_dir(&self) -> &std::path::Path {
        self.store.dir()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        // A panic while holding the lock leaves the files intact, because
        // every save is a whole-file replace.
        self.write.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---- setup -----------------------------------------------------------

    pub fn detect_tools(&self) -> Vec<ToolInfo> {
        tools::detect_all()
    }

    pub fn setup(&self) -> Result<SetupView> {
        let mut state: SetupState = self.store.load(SETUP)?;
        state.normalise();
        self.view(state)
    }

    /// The setup choices with everything that still stops setup from
    /// finishing, including a chosen tool that reported it is signed out.
    fn view(&self, state: SetupState) -> Result<SetupView> {
        let mut problems = state.problems();
        let reported: Vec<Discovery> = self.store.load(DISCOVERY)?;
        for plan in state.enabled_plans() {
            let signed_out = reported
                .iter()
                .any(|d| d.tool == plan.tool && d.signed_in == Some(false));
            if signed_out {
                problems.push(format!(
                    "{} is not signed in. Sign in on the first step, or leave it out.",
                    plan.tool.name()
                ));
            }
        }
        Ok(SetupView { state, problems })
    }

    /// Opens a window that runs a tool's own sign-in. The customer signs
    /// in there; the app sees nothing of it.
    pub fn open_sign_in(&self, tool: ToolId) -> Result<SignIn> {
        tools::signin::open_sign_in(tool)
    }

    /// Saves the customer's setup choices as they are, complete or not.
    pub fn save_setup(&self, mut state: SetupState) -> Result<SetupView> {
        let _guard = self.lock();
        state.normalise();
        // Store the repository address in one form, however it was typed.
        if let Some(address) = state
            .repository
            .as_deref()
            .and_then(github::canonical_address)
        {
            state.repository = Some(address);
        }
        // Only `finish_setup` may mark setup as completed, and a change that
        // breaks a finished setup reopens it.
        let was_completed = self.store.load::<SetupState>(SETUP)?.completed;
        state.completed = was_completed && state.is_ready();
        self.store.save(SETUP, &state)?;
        if state.completed {
            self.appoint_product_owner(&state)?;
        }
        self.view(state)
    }

    /// Finishes setup: checks the choices and appoints the product owner.
    pub fn finish_setup(&self) -> Result<SetupView> {
        let _guard = self.lock();
        let mut state: SetupState = self.store.load(SETUP)?;
        state.normalise();
        let problems = self.view(state.clone())?.problems;
        if !problems.is_empty() {
            return Err(EngineError::SetupIncomplete(problems.join(" ")));
        }
        state.completed = true;
        self.store.save(SETUP, &state)?;
        self.appoint_product_owner(&state)?;
        self.view(state)
    }

    fn appoint_product_owner(&self, state: &SetupState) -> Result<()> {
        if let Some(choice) = &state.product_owner {
            let mut org: Org = self.store.load(ORG)?;
            org.appoint_product_owner(choice.tool, choice.model.clone());
            self.store.save(ORG, &org)?;
        }
        Ok(())
    }

    pub fn git_info(&self) -> GitInfo {
        github::git_info()
    }

    /// The link to GitHub's own page for creating the product's repository.
    pub fn new_repository_link(&self, product: &str) -> Result<NewRepositoryLink> {
        github::new_repository_link(product)
    }

    pub fn check_repository(&self, address: &str) -> RepositoryCheck {
        github::check_repository(address)
    }

    /// Asks a tool about itself: sign-in, plan, models and limits. Runs no
    /// session and uses none of the customer's plan. The answer is kept so
    /// the other screens can show it.
    pub fn discover(&self, tool: ToolId) -> Result<Discovery> {
        let found = match (self.connectors)(tool) {
            Ok(connector) => connector.discover(),
            Err(e @ EngineError::ToolMissing { .. }) => Discovery::failed(tool, e.to_string()),
            Err(e) => return Err(e),
        };
        let _guard = self.lock();
        let mut all: Vec<Discovery> = self.store.load(DISCOVERY)?;
        all.retain(|d| d.tool != tool);
        all.push(found.clone());
        self.store.save(DISCOVERY, &all)?;
        Ok(found)
    }

    /// What each tool last reported about itself.
    pub fn discoveries(&self) -> Result<Vec<Discovery>> {
        self.store.load(DISCOVERY)
    }

    /// Sends one short test message through a tool, to confirm it answers
    /// with the customer's own sign-in. This uses a little of their quota.
    pub fn probe(&self, tool: ToolId, model: Option<String>) -> Result<ProbeResult> {
        let workdir = self.store.dir().join("probe");
        std::fs::create_dir_all(&workdir)?;
        let request = SessionRequest {
            prompt: PROBE_PROMPT.to_string(),
            role_card: None,
            workdir,
            model: model.filter(|m| !m.trim().is_empty()),
            write_access: false,
            timeout: PROBE_TIMEOUT,
        };

        let outcome = (self.connectors)(tool).and_then(|c| c.run(&request));
        match outcome {
            Ok(result) => {
                self.record_usage(tool, None, result.usage, result.cost_usd)?;
                Ok(ProbeResult {
                    tool,
                    answered: true,
                    message: result.text.trim().to_string(),
                    model: result.model,
                    usage: result.usage,
                })
            }
            // Problems with the tool are a result the customer should see,
            // not a failure of the app.
            Err(
                e @ (EngineError::ToolMissing { .. }
                | EngineError::Timeout { .. }
                | EngineError::ToolFailed { .. }
                | EngineError::BadOutput { .. }),
            ) => Ok(ProbeResult {
                tool,
                answered: false,
                message: e.to_string(),
                model: None,
                usage: Usage::default(),
            }),
            Err(e) => Err(e),
        }
    }

    fn record_usage(
        &self,
        tool: ToolId,
        seat: Option<&str>,
        usage: Usage,
        cost_usd: Option<f64>,
    ) -> Result<()> {
        let _guard = self.lock();
        let mut ledger: UsageLedger = self.store.load(USAGE)?;
        ledger.record(tool, seat, usage, cost_usd);
        self.store.save(USAGE, &ledger)
    }

    // ---- product owner chat ---------------------------------------------

    pub fn chat_history(&self) -> Result<Chat> {
        self.store.load(CHAT)
    }

    /// Sends the customer's message to the product owner and returns the
    /// answer. If the tool fails, nothing is saved and the error is returned.
    pub fn chat_send(&self, message: &str) -> Result<ChatTurn> {
        let message = message.trim();
        if message.is_empty() {
            return Err(EngineError::Rule("write a message first".into()));
        }

        let (state, org, chat) = {
            let _guard = self.lock();
            let mut state: SetupState = self.store.load(SETUP)?;
            state.normalise();
            (
                state,
                self.store.load::<Org>(ORG)?,
                self.store.load::<Chat>(CHAT)?,
            )
        };
        if !state.completed {
            return Err(EngineError::SetupIncomplete(
                "Finish setup before talking to the product owner.".into(),
            ));
        }
        let seat = org
            .product_owner()
            .ok_or_else(|| EngineError::NotFound("the product owner seat".into()))?;
        let tool = seat
            .tool
            .ok_or_else(|| EngineError::NotFound("the product owner's tool".into()))?;

        // The product owner reads the workspace but does not change it.
        let workdir = match state.workspace.as_deref() {
            Some(dir) if std::path::Path::new(dir).is_dir() => PathBuf::from(dir),
            _ => self.store.dir().to_path_buf(),
        };
        let request = SessionRequest {
            prompt: chat.prompt_for(message, CHAT_CONTEXT_TURNS),
            role_card: rolecards::starter(Role::ProductOwner).map(str::to_string),
            workdir,
            model: seat.model.clone(),
            write_access: false,
            timeout: CHAT_TIMEOUT,
        };
        let result = (self.connectors)(tool)?.run(&request)?;

        let turn = {
            let _guard = self.lock();
            let mut chat: Chat = self.store.load(CHAT)?;
            chat.push_customer(message);
            let turn = chat
                .push_product_owner(result.text.trim(), tool, result.usage)
                .clone();
            self.store.save(CHAT, &chat)?;
            turn
        };
        self.record_usage(tool, Some(&seat.id), result.usage, result.cost_usd)?;
        Ok(turn)
    }

    // ---- change requests --------------------------------------------------

    pub fn add_change_request(&self, text: &str, urgency: Urgency) -> Result<ChangeRequest> {
        let _guard = self.lock();
        let mut backlog: Backlog = self.store.load(BACKLOG)?;
        let added = backlog.add_change_request(text, urgency)?.clone();
        self.store.save(BACKLOG, &backlog)?;
        Ok(added)
    }

    // ---- dashboard --------------------------------------------------------

    pub fn snapshot(&self) -> Result<Snapshot> {
        let mut state: SetupState = self.store.load(SETUP)?;
        state.normalise();
        let org: Org = self.store.load(ORG)?;
        let backlog: Backlog = self.store.load(BACKLOG)?;
        let ledger: UsageLedger = self.store.load(USAGE)?;
        let discoveries: Vec<Discovery> = self.store.load(DISCOVERY)?;

        let seats = org.seats.iter().map(seat_view).collect();

        let processes = Process::V
            .into_iter()
            .map(|p| {
                let role = Role::for_process(p);
                let packages = || backlog.work_packages.iter().filter(move |w| w.process == p);
                ProcessView {
                    key: p.key().to_string(),
                    title: p.title().to_string(),
                    side: p.side(),
                    scope: p.scope(),
                    role_title: role.map(|r| r.title().to_string()).unwrap_or_default(),
                    verified_by: p.verified_by().map(|v| v.key().to_string()),
                    active_seats: org
                        .seats
                        .iter()
                        .filter(|s| Some(s.role) == role && s.state == SeatState::Active)
                        .count(),
                    queued: packages()
                        .filter(|w| w.status == WorkStatus::Queued)
                        .count(),
                    in_progress: packages().filter(|w| w.status.in_progress()).count(),
                    done: packages()
                        .filter(|w| w.status == WorkStatus::Merged)
                        .count(),
                    failed: packages()
                        .filter(|w| w.status == WorkStatus::Failed)
                        .count(),
                }
            })
            .collect();

        let usage = state
            .enabled_plans()
            .map(|plan| {
                let totals = ledger.totals(plan.tool);
                ToolUsageView {
                    tool: plan.tool,
                    name: plan.tool.name().to_string(),
                    share_percent: plan.share_percent,
                    preferred: plan.preferred,
                    sessions: totals.sessions,
                    usage: totals.usage,
                    discovery: discoveries.iter().find(|d| d.tool == plan.tool).cloned(),
                }
            })
            .collect();

        Ok(Snapshot {
            setup_completed: state.completed,
            repository: state.repository.clone(),
            workspace: state.workspace.clone(),
            seats,
            processes,
            work: WorkCounts {
                queued: backlog.count(WorkStatus::Queued),
                running: backlog.count(WorkStatus::Running),
                verifying: backlog.count(WorkStatus::Verifying),
                merged: backlog.count(WorkStatus::Merged),
                failed: backlog.count(WorkStatus::Failed),
            },
            change_requests: backlog.change_requests.clone(),
            usage,
        })
    }
}

fn seat_view(seat: &Seat) -> SeatView {
    SeatView {
        id: seat.id.clone(),
        role: seat.role,
        role_title: seat.role.title().to_string(),
        work: seat
            .role
            .processes()
            .iter()
            .map(|p| p.title().to_string())
            .collect(),
        scope: seat.scope.clone(),
        state: seat.state,
        standing: seat.role.standing(),
        tool: seat.tool,
        model: seat.model.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::ProductOwnerChoice;
    use crate::tools::SessionResult;
    use std::sync::Arc;

    /// A stand-in for a vendor tool. Records what it was asked.
    struct Fake {
        tool: ToolId,
        fail_with: Option<String>,
        seen: Arc<Mutex<Vec<SessionRequest>>>,
    }

    impl Connector for Fake {
        fn tool(&self) -> ToolId {
            self.tool
        }

        fn discover(&self) -> Discovery {
            Discovery {
                signed_in: Some(self.fail_with.is_none()),
                plan: Some("fake plan".into()),
                limits: vec![crate::tools::Limit {
                    name: "Weekly".into(),
                    remaining_percent: Some(92.0),
                    resets_at: Some(1_797_070_192),
                }],
                ..Discovery::new(self.tool)
            }
        }

        fn run(&self, request: &SessionRequest) -> Result<SessionResult> {
            self.seen.lock().unwrap().push(request.clone());
            if let Some(message) = &self.fail_with {
                return Err(EngineError::ToolFailed {
                    tool: self.tool.name().to_string(),
                    message: message.clone(),
                });
            }
            Ok(SessionResult {
                text: format!("answer {}", self.seen.lock().unwrap().len()),
                session_id: Some("s".into()),
                model: Some("fake-model".into()),
                usage: Usage {
                    input_tokens: 100,
                    output_tokens: 10,
                    cached_input_tokens: 0,
                },
                cost_usd: None,
            })
        }
    }

    struct Fixture {
        engine: Engine,
        seen: Arc<Mutex<Vec<SessionRequest>>>,
        workspace: tempfile::TempDir,
        _data: tempfile::TempDir,
    }

    fn fixture(fail_with: Option<&str>) -> Fixture {
        let data = tempfile::tempdir().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_for_factory = seen.clone();
        let fail_with = fail_with.map(str::to_string);
        let engine = Engine::with_connectors(
            data.path(),
            Box::new(move |tool| {
                Ok(Box::new(Fake {
                    tool,
                    fail_with: fail_with.clone(),
                    seen: seen_for_factory.clone(),
                }) as Box<dyn Connector>)
            }),
        )
        .unwrap();
        Fixture {
            engine,
            seen,
            workspace,
            _data: data,
        }
    }

    fn complete_setup(f: &Fixture) {
        let mut state = f.engine.setup().unwrap().state;
        for plan in &mut state.plans {
            plan.enabled = plan.tool == ToolId::ClaudeCode;
        }
        state.repository = Some("https://github.com/owner/product".into());
        state.workspace = Some(f.workspace.path().display().to_string());
        state.product_owner = Some(ProductOwnerChoice {
            tool: ToolId::ClaudeCode,
            model: Some("frontier".into()),
        });
        f.engine.save_setup(state).unwrap();
        f.engine.finish_setup().unwrap();
    }

    #[test]
    fn a_new_install_starts_with_setup_open() {
        let f = fixture(None);
        let view = f.engine.setup().unwrap();
        assert!(!view.state.completed);
        assert!(!view.problems.is_empty());
        assert!(f.engine.finish_setup().is_err());
        assert!(f.engine.snapshot().unwrap().seats.is_empty());
    }

    #[test]
    fn the_repository_address_is_stored_in_one_form() {
        let f = fixture(None);
        let mut state = f.engine.setup().unwrap().state;
        state.repository = Some("git@github.com:owner/product.git".into());
        let saved = f.engine.save_setup(state).unwrap();
        assert_eq!(
            saved.state.repository.as_deref(),
            Some("https://github.com/owner/product")
        );
    }

    #[test]
    fn saving_cannot_mark_setup_as_completed() {
        let f = fixture(None);
        let mut state = f.engine.setup().unwrap().state;
        state.completed = true;
        let saved = f.engine.save_setup(state).unwrap();
        assert!(!saved.state.completed);
    }

    #[test]
    fn finishing_setup_appoints_the_product_owner() {
        let f = fixture(None);
        complete_setup(&f);
        let snap = f.engine.snapshot().unwrap();
        assert!(snap.setup_completed);
        assert_eq!(snap.seats.len(), 1);
        let po = &snap.seats[0];
        assert_eq!(po.role, Role::ProductOwner);
        assert_eq!(po.tool, Some(ToolId::ClaudeCode));
        assert_eq!(po.model.as_deref(), Some("frontier"));
        let needs = snap.processes.iter().find(|p| p.key == "needs").unwrap();
        assert_eq!(needs.active_seats, 1);
        assert_eq!(needs.title, "Customer needs");
        assert_eq!(po.work, ["Customer needs", "Planning", "Change requests"]);
        assert_eq!(snap.processes.len(), 11);
    }

    #[test]
    fn changing_the_product_owner_after_setup_updates_the_seat() {
        let f = fixture(None);
        complete_setup(&f);
        let mut state = f.engine.setup().unwrap().state;
        for plan in &mut state.plans {
            if plan.tool == ToolId::Codex {
                plan.enabled = true;
            }
        }
        state.product_owner = Some(ProductOwnerChoice {
            tool: ToolId::Codex,
            model: None,
        });
        let saved = f.engine.save_setup(state).unwrap();
        assert!(saved.state.completed);
        let snap = f.engine.snapshot().unwrap();
        assert_eq!(snap.seats.len(), 1);
        assert_eq!(snap.seats[0].tool, Some(ToolId::Codex));
    }

    #[test]
    fn breaking_a_finished_setup_reopens_it() {
        let f = fixture(None);
        complete_setup(&f);
        let mut state = f.engine.setup().unwrap().state;
        state.repository = None;
        let saved = f.engine.save_setup(state).unwrap();
        assert!(!saved.state.completed);
    }

    #[test]
    fn a_probe_reports_the_answer_and_records_usage() {
        let f = fixture(None);
        let probe = f
            .engine
            .probe(ToolId::ClaudeCode, Some("  ".into()))
            .unwrap();
        assert!(probe.answered);
        assert_eq!(probe.model.as_deref(), Some("fake-model"));
        let seen = f.seen.lock().unwrap();
        assert_eq!(
            seen[0].model, None,
            "a blank model means the tool's default"
        );
        assert!(!seen[0].write_access);
    }

    #[test]
    fn a_failed_probe_is_a_result_not_an_error() {
        let f = fixture(Some("Not signed in"));
        let probe = f.engine.probe(ToolId::Codex, None).unwrap();
        assert!(!probe.answered);
        assert!(probe.message.contains("Not signed in"));
    }

    #[test]
    fn what_a_tool_reports_is_kept_and_shown_with_its_usage() {
        let f = fixture(None);
        complete_setup(&f);
        let first = f.engine.discover(ToolId::ClaudeCode).unwrap();
        assert_eq!(first.signed_in, Some(true));
        // Asking again replaces the earlier answer.
        f.engine.discover(ToolId::ClaudeCode).unwrap();
        assert_eq!(f.engine.discoveries().unwrap().len(), 1);

        let snap = f.engine.snapshot().unwrap();
        let reported = snap.usage[0].discovery.as_ref().unwrap();
        assert_eq!(reported.plan.as_deref(), Some("fake plan"));
        assert_eq!(reported.limits[0].remaining_percent, Some(92.0));
        assert!(
            f.seen.lock().unwrap().is_empty(),
            "discovery runs no session"
        );
    }

    #[test]
    fn setup_does_not_finish_with_a_chosen_tool_signed_out() {
        // The stand-in tool reports itself signed out when it is set to fail.
        let f = fixture(Some("Not logged in"));
        let mut state = f.engine.setup().unwrap().state;
        for plan in &mut state.plans {
            plan.enabled = plan.tool == ToolId::ClaudeCode;
        }
        state.repository = Some("https://github.com/owner/product".into());
        state.workspace = Some(f.workspace.path().display().to_string());
        state.product_owner = Some(ProductOwnerChoice {
            tool: ToolId::ClaudeCode,
            model: None,
        });
        f.engine.save_setup(state).unwrap();
        f.engine.discover(ToolId::ClaudeCode).unwrap();

        let view = f.engine.setup().unwrap();
        assert_eq!(view.problems.len(), 1);
        assert!(view.problems[0].contains("Claude Code is not signed in"));
        assert!(f.engine.finish_setup().is_err());
    }

    #[test]
    fn chat_needs_a_finished_setup() {
        let f = fixture(None);
        assert!(matches!(
            f.engine.chat_send("hello"),
            Err(EngineError::SetupIncomplete(_))
        ));
    }

    #[test]
    fn chat_sends_the_role_card_and_keeps_the_conversation() {
        let f = fixture(None);
        complete_setup(&f);

        let first = f.engine.chat_send("Build a notes app").unwrap();
        assert_eq!(first.text, "answer 1");
        f.engine.chat_send("Just for me").unwrap();

        let seen = f.seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(
            seen[0]
                .role_card
                .as_deref()
                .unwrap()
                .contains("product owner")
        );
        assert_eq!(seen[0].model.as_deref(), Some("frontier"));
        assert!(
            !seen[0].write_access,
            "the product owner does not change files"
        );
        assert_eq!(seen[0].workdir, f.workspace.path());
        assert!(seen[1].prompt.contains("Customer: Build a notes app"));
        assert!(seen[1].prompt.contains("Product owner: answer 1"));
        drop(seen);

        let history = f.engine.chat_history().unwrap();
        assert_eq!(history.turns.len(), 4);

        let snap = f.engine.snapshot().unwrap();
        assert_eq!(snap.usage.len(), 1);
        assert_eq!(snap.usage[0].sessions, 2);
        assert_eq!(snap.usage[0].usage.input_tokens, 200);
    }

    #[test]
    fn a_failed_chat_message_is_not_saved() {
        let f = fixture(Some("usage limit reached"));
        complete_setup(&f);
        let err = f.engine.chat_send("hello").unwrap_err().to_string();
        assert!(err.contains("usage limit reached"));
        assert!(f.engine.chat_history().unwrap().turns.is_empty());
    }

    #[test]
    fn change_requests_are_kept_and_shown() {
        let f = fixture(None);
        f.engine
            .add_change_request("Add export to PDF", Urgency::Backlog)
            .unwrap();
        assert!(
            f.engine
                .add_change_request(" ", Urgency::Immediate)
                .is_err()
        );
        let snap = f.engine.snapshot().unwrap();
        assert_eq!(snap.change_requests.len(), 1);
        assert_eq!(snap.change_requests[0].text, "Add export to PDF");
    }
}
