//! The one entry point the desktop app talks to.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::budget::UsageLedger;
use crate::chat::{Chat, ChatTurn};
use crate::error::{EngineError, Result};
use crate::frontier::{self, Comparison, Offered};
use crate::github::{self, GitInfo, NewRepositoryLink, RepositoryCheck};
use crate::interview::{self, TestResult};
use crate::lifecycle::{Process, Scope, Side};
use crate::plan::{Part, Plan, Saved};
use crate::repo;
use crate::rolecards;
use crate::seat::{Org, Role, Seat, SeatState};
use crate::setup::SetupState;
use crate::store::Store;
use crate::tools::{self, Connector, Discovery, SessionRequest, SignIn, ToolId, ToolInfo, Usage};
use crate::work::{Backlog, ChangeRequest, Urgency, WorkStatus};

#[path = "engine_build.rs"]
mod building;
pub use building::{BuildOptions, Built};

const SETUP: &str = "setup";
const ORG: &str = "org";
const BACKLOG: &str = "backlog";
const CHAT: &str = "chat";
const USAGE: &str = "usage";
const DISCOVERY: &str = "discovery";
const PLAN: &str = "plan";
const ACTIVITY: &str = "activity";
/// How many past events are kept.
const ACTIVITY_KEPT: usize = 200;

/// How many earlier turns travel with each product owner session.
const CHAT_CONTEXT_TURNS: usize = 30;
const PROBE_TIMEOUT: Duration = Duration::from_secs(180);
const INTERVIEWS: &str = "interviews";
const FRONTIER: &str = "frontier";
const BUILD: &str = "build";
const BUILT: &str = "built";
const SEARCH_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const HELP_TIMEOUT: Duration = Duration::from_secs(20);
/// How much of a tool's help text is handed to the model.
const HELP_KEPT: usize = 12_000;
const TEST_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const CHAT_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const PLAN_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const PROBE_PROMPT: &str = "Reply with the single word READY and nothing else.";

type ConnectorFactory = dyn Fn(ToolId) -> Result<Box<dyn Connector>> + Send + Sync;

pub struct Engine {
    store: Store,
    connectors: Box<ConnectorFactory>,
    /// Held while data is read, changed and saved, so two commands cannot
    /// overwrite each other. Never held while a vendor tool runs.
    write: Mutex<()>,
    /// What each seat is doing right now, by seat id. Only in memory: a
    /// seat is working exactly while one of its sessions runs.
    working: Mutex<HashMap<String, String>>,
    /// True while a stage is being built, so that only one runs.
    building: std::sync::atomic::AtomicBool,
    /// Set when the customer asked the build to stop. It stops after the
    /// session that is running.
    stop_build: std::sync::atomic::AtomicBool,
    /// The windows opened for known tools (install, sign-in, update), by
    /// tool id, so the app can tell when the customer has closed one.
    windows: Mutex<HashMap<String, std::process::Child>>,
    /// When set, records are committed on this PC and not sent to GitHub.
    /// Set by OMNIFORGE_KEEP_LOCAL, for test runs.
    keep_records_local: bool,
    /// Stands in for the repository's address in test runs, so that they
    /// never write to a real repository. Set by OMNIFORGE_TEST_REPOSITORY.
    git_remote: Option<String>,
}

/// A chosen model as a tool is given it: the model's own name, how to
/// reach its service if it belongs to one, and the profile if the tool is
/// known only through one.
type Reached = (
    Option<String>,
    Option<tools::ServiceAccess>,
    Option<crate::profile::Profile>,
);

/// A seat at work. The seat is free again when this is dropped, also when
/// its session fails.
struct Working<'a> {
    engine: &'a Engine,
    seat: String,
}

impl Drop for Working<'_> {
    fn drop(&mut self) {
        self.engine
            .working
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.seat);
    }
}

/// Something that happened in the organisation, for the live view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Seconds since 1970.
    pub at: u64,
    /// The seat it concerns, if any.
    pub seat: Option<String>,
    pub text: String,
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
    /// The seat that recruited this one. None for the product owner, whom
    /// the customer appoints.
    pub recruited_by: Option<String>,
    /// What the seat is doing right now, if it is working.
    pub working_on: Option<String>,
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
    /// The latest events, newest first.
    pub activity: Vec<Event>,
    /// What the product's industry adds, once the customer approved it.
    pub industry: Option<crate::plan::Industry>,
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
            working: Mutex::new(HashMap::new()),
            building: std::sync::atomic::AtomicBool::new(false),
            stop_build: std::sync::atomic::AtomicBool::new(false),
            windows: Mutex::new(HashMap::new()),
            keep_records_local: std::env::var_os("OMNIFORGE_KEEP_LOCAL").is_some(),
            git_remote: std::env::var("OMNIFORGE_TEST_REPOSITORY")
                .ok()
                .filter(|address| !address.trim().is_empty()),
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
                    "{} is not signed in. Sign in to it, or leave it out.",
                    plan.tool.name()
                ));
            }
        }
        // The product owner plans and recruits everything else, so its
        // model has to have passed the entrance test.
        if let Some(choice) = &state.product_owner
            && !self.passed_entrance_test(choice.tool, choice.model.as_deref())?
        {
            problems.push(
                "The product owner's model has not passed the entrance test. Run the test on the product owner step."
                    .to_string(),
            );
        }
        Ok(SetupView { state, problems })
    }

    /// Whether the variable that holds a service's key is set for this
    /// app. Only that it exists is looked at; its value is not read.
    pub fn key_variable_set(&self, variable: &str) -> bool {
        std::env::var_os(variable.trim()).is_some()
    }

    /// Whether a service's key exists, for the app and for the account.
    pub fn key_state(&self, variable: &str) -> tools::KeyState {
        tools::signin::key_state(variable)
    }

    /// Opens a window where the customer enters a service's key. The key
    /// goes to their account on this PC, not through the app.
    pub fn open_key_entry(&self, variable: &str, service: &str) -> Result<tools::Opened> {
        tools::signin::open_key_entry(variable, service)
    }

    /// Opens a window that installs a tool with its maker's own command.
    pub fn open_install(&self, tool: ToolId) -> Result<tools::Opened> {
        tools::signin::open_install(tool)
    }

    /// Turns a chosen model into what the tool is given: the model's own
    /// name and, for a model of a service the customer added, how the tool
    /// reaches that service.
    fn reach(&self, tool: ToolId, model: Option<String>) -> Result<Reached> {
        if tool == ToolId::Other {
            // The model names the tool's profile, and perhaps a model of it.
            let chosen = model.unwrap_or_default();
            let (id, named) = match tools::split_via(&chosen) {
                (Some(id), named) => (id, Some(named.to_string())),
                (None, whole) => (whole, None),
            };
            let state: SetupState = self.store.load(SETUP)?;
            let profile = state
                .profiles
                .iter()
                .find(|p| p.id == id)
                .ok_or_else(|| {
                    EngineError::Rule("that tool is not among the tools you added".into())
                })?
                .clone();
            return Ok((named, None, Some(profile)));
        }
        let Some(chosen) = model else {
            return Ok((None, None, None));
        };
        let (Some(id), named) = tools::split_via(&chosen) else {
            return Ok((Some(chosen), None, None));
        };
        let state: SetupState = self.store.load(SETUP)?;
        let service = state
            .services
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| EngineError::Rule(format!("the service {id} is not set up")))?;
        if !ToolId::CARRIERS.contains(&tool) {
            return Err(EngineError::Rule(format!(
                "{} cannot reach {}. Codex and OpenCode can",
                tool.name(),
                service.name
            )));
        }
        if let Some(variable) = &service.key_variable
            && !self.key_variable_set(variable)
        {
            return Err(EngineError::Rule(format!(
                "the variable {variable}, which holds the key for {}, is not set for OmniForge. Set it, then close OmniForge and open it again",
                service.name
            )));
        }
        Ok((Some(named.to_string()), Some(service.access()), None))
    }

    /// One read-only session of a tool and model outside any seat, for
    /// tests and comparisons. What it used is recorded.
    fn ask(
        &self,
        tool: ToolId,
        model: Option<String>,
        prompt: String,
        timeout: Duration,
    ) -> Result<crate::tools::SessionResult> {
        let workdir = self.store.dir().join("probe");
        std::fs::create_dir_all(&workdir)?;
        let (named, service, profile) = self.reach(tool, model)?;
        let request = SessionRequest {
            prompt,
            role_card: None,
            workdir,
            model: named,
            write_access: false,
            network: false,
            service,
            profile,
            timeout,
        };
        let result = (self.connectors)(tool)?.run(&request)?;
        self.record_usage(tool, None, result.usage, result.cost_usd)?;
        Ok(result)
    }

    /// The models each chosen tool offers: what it reported, and the
    /// models of the services it can reach.
    fn offered(&self) -> Result<Vec<Offered>> {
        let mut state: SetupState = self.store.load(SETUP)?;
        state.normalise();
        let reported: Vec<Discovery> = self.store.load(DISCOVERY)?;
        let mut offered = Vec::new();
        let mut services_listed = false;
        for plan in state.enabled_plans() {
            let mut models: Vec<(String, String)> = reported
                .iter()
                .filter(|d| d.tool == plan.tool)
                .flat_map(|d| d.models.iter().map(|m| (m.id.clone(), m.name.clone())))
                .collect();
            // A service is listed once, under the first tool that reaches it.
            if ToolId::CARRIERS.contains(&plan.tool) && !services_listed {
                services_listed = true;
                for service in &state.services {
                    for model in &service.models {
                        models.push((
                            tools::via(&service.id, model),
                            format!("{model} from {}", service.name),
                        ));
                    }
                }
            }
            // A signed-in tool that lists no models (Claude Code) still
            // takes part: the searching model names its model.
            let signed_out = reported
                .iter()
                .any(|d| d.tool == plan.tool && d.signed_in == Some(false));
            let open = models.is_empty() && plan.tool == ToolId::ClaudeCode && !signed_out;
            if !models.is_empty() || open {
                offered.push(Offered {
                    tool: plan.tool,
                    models,
                    open,
                });
            }
        }
        Ok(offered)
    }

    /// Reads a command-line tool's own help text and has a model that
    /// passed the entrance test propose how to run it. Nothing is saved
    /// and the tool is not run beyond asking for its help.
    pub fn profile_propose(
        &self,
        command: &str,
        tool: ToolId,
        model: Option<String>,
    ) -> Result<crate::profile::Profile> {
        use crate::profile::{self, Proposal};

        let model = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());
        if !self.passed_entrance_test(tool, model.as_deref())? {
            return Err(EngineError::Rule(
                "the model that reads the help text must pass the entrance test first".into(),
            ));
        }
        let command = command.trim();
        let program = self.profile_command(command)?;

        let help_of = |args: &[&str]| -> String {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            let text = tools::process::run(&program, &args, None, &[], None, HELP_TIMEOUT)
                .ok()
                .flatten()
                .map(|out| {
                    if out.stdout.trim().is_empty() {
                        out.stderr
                    } else {
                        out.stdout
                    }
                })
                .unwrap_or_default();
            text.chars().take(HELP_KEPT).collect()
        };
        let mut help = vec![(format!("{command} --help"), help_of(&["--help"]))];
        if help[0].1.trim().is_empty() {
            help = vec![(format!("{command} -h"), help_of(&["-h"]))];
        }
        if help[0].1.trim().is_empty() {
            return Err(EngineError::Rule(format!(
                "{command} printed no help text, so there is nothing to work a profile out from"
            )));
        }

        // The model may ask once for the help of a subcommand.
        for round in 0..2 {
            let answer = self.ask(
                tool,
                model.clone(),
                profile::request(command, &help),
                SEARCH_TIMEOUT,
            )?;
            match profile::read(&answer.text, command)? {
                Proposal::Ready(profile) => return Ok(profile),
                Proposal::NeedsHelp(subcommands) if round == 0 => {
                    for sub in subcommands.iter().take(2) {
                        help.push((format!("{command} {sub} --help"), help_of(&[sub, "--help"])));
                    }
                }
                Proposal::NeedsHelp(_) => break,
            }
        }
        Err(EngineError::Rule(
            "the model could not work out how to run this tool from its help text".into(),
        ))
    }

    /// Runs a profile once with a short test message, so the customer
    /// sees that it answers before they accept it.
    pub fn profile_check(&self, profile: crate::profile::Profile) -> Result<ProbeResult> {
        let workdir = self.store.dir().join("probe");
        std::fs::create_dir_all(&workdir)?;
        let request = SessionRequest {
            prompt: PROBE_PROMPT.to_string(),
            role_card: None,
            workdir,
            model: None,
            write_access: false,
            network: false,
            service: None,
            profile: Some(profile),
            timeout: PROBE_TIMEOUT,
        };
        let outcome = (self.connectors)(ToolId::Other).and_then(|c| c.run(&request));
        Ok(match outcome {
            Ok(result) => ProbeResult {
                tool: ToolId::Other,
                answered: true,
                message: result.text.trim().to_string(),
                model: result.model,
                usage: result.usage,
            },
            Err(EngineError::Rule(why)) => ProbeResult {
                tool: ToolId::Other,
                answered: false,
                message: why,
                model: None,
                usage: Usage::default(),
            },
            Err(
                e @ (EngineError::ToolMissing { .. }
                | EngineError::Timeout { .. }
                | EngineError::ToolFailed { .. }
                | EngineError::UnknownModel { .. }
                | EngineError::ToolTooOld { .. }
                | EngineError::BadOutput { .. }),
            ) => ProbeResult {
                tool: ToolId::Other,
                answered: false,
                message: e.to_string(),
                model: None,
                usage: Usage::default(),
            },
            Err(e) => return Err(e),
        })
    }

    /// The last search and comparison, if there was one.
    pub fn strongest(&self) -> Result<Option<Comparison>> {
        self.store.load(FRONTIER)
    }

    /// Finds the strongest model the customer has. The given model, which
    /// must have passed the entrance test, searches the web for each
    /// maker's strongest model among those the tools offer. Each one found
    /// takes the entrance test. If more than one passes, they answer one
    /// task and the answers are marked with the names hidden.
    pub fn find_strongest(&self, tool: ToolId, model: Option<String>) -> Result<Comparison> {
        let model = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());
        if !self.passed_entrance_test(tool, model.as_deref())? {
            return Err(EngineError::Rule(
                "the model that searches must pass the entrance test first".into(),
            ));
        }
        let offered = self.offered()?;
        if offered.is_empty() {
            return Err(EngineError::Rule(
                "no tool has reported its models yet. Let the tools report on the second step first"
                    .into(),
            ));
        }
        let searched_by = match &model {
            Some(model) => format!("{}, {model}", tool.name()),
            None => tool.name().to_string(),
        };

        let found = self.ask(
            tool,
            model.clone(),
            frontier::search_request(&offered),
            SEARCH_TIMEOUT,
        )?;
        let (mut contenders, missing) = frontier::read_search(&found.text, &offered)?;

        // Every contender takes the entrance test, unless it has passed.
        for contender in &mut contenders {
            contender.passed_test = if self
                .passed_entrance_test(contender.tool, Some(&contender.model))?
            {
                true
            } else {
                let result = self.entrance_test(contender.tool, Some(contender.model.clone()))?;
                // The test may have found the name the tool accepts.
                if let Some(accepted) = result.model {
                    contender.model = accepted;
                }
                if let Some(problem) = result.problem {
                    contender.problem = Some(problem);
                }
                result.passed
            };
        }

        let mut comparison = Comparison {
            at: crate::ids::now(),
            searched_by,
            task: None,
            guide: Vec::new(),
            contenders,
            proposed: None,
            missing,
        };
        let in_the_running: Vec<usize> = comparison
            .contenders
            .iter()
            .enumerate()
            .filter(|(_, c)| c.passed_test)
            .map(|(i, _)| i)
            .collect();

        if in_the_running.len() > 1 {
            let written = self.ask(
                tool,
                model.clone(),
                frontier::TASK_REQUEST.to_string(),
                SEARCH_TIMEOUT,
            )?;
            let task = frontier::read_task(&written.text)?;

            let mut answers: Vec<(usize, String)> = Vec::new();
            for &i in &in_the_running {
                let contender = &mut comparison.contenders[i];
                let started = std::time::Instant::now();
                match self.ask(
                    contender.tool,
                    Some(contender.model.clone()),
                    frontier::answer_request(&task),
                    SEARCH_TIMEOUT,
                ) {
                    Ok(result) => {
                        contender.seconds = Some(started.elapsed().as_secs_f64());
                        contender.usage = Some(result.usage);
                        answers.push((i, result.text));
                    }
                    Err(
                        e @ (EngineError::Rule(_)
                        | EngineError::ToolMissing { .. }
                        | EngineError::Timeout { .. }
                        | EngineError::ToolFailed { .. }
                        | EngineError::UnknownModel { .. }
                        | EngineError::ToolTooOld { .. }
                        | EngineError::BadOutput { .. }),
                    ) => contender.problem = Some(e.to_string()),
                    Err(e) => return Err(e),
                }
            }

            if answers.len() > 1 {
                // The marker sees the answers mixed, under letters.
                let order = frontier::shown_order(answers.len(), comparison.at);
                let shown: Vec<String> = order.iter().map(|&n| answers[n].1.clone()).collect();
                let marked = self.ask(
                    tool,
                    model,
                    frontier::judge_request(&task, &shown),
                    SEARCH_TIMEOUT,
                )?;
                let marks = frontier::read_marks(&marked.text, shown.len(), task.guide.len())?;
                for (position, mark) in marks.into_iter().enumerate() {
                    let contender = &mut comparison.contenders[answers[order[position]].0];
                    match mark {
                        Some((points, note)) => {
                            contender.points = Some(points);
                            contender.note = Some(note).filter(|n| !n.is_empty());
                        }
                        None => contender.problem = Some("the marker left this answer out".into()),
                    }
                }
            }
            comparison.task = Some(task.task);
            comparison.guide = task.guide;
        }
        comparison.proposed = frontier::propose(&comparison.contenders);

        let _guard = self.lock();
        self.store.save(FRONTIER, &Some(comparison.clone()))?;
        if let Some(i) = comparison.proposed {
            let best = &comparison.contenders[i];
            self.note(
                None,
                format!(
                    "The search for the strongest model proposed {} through {}",
                    best.name,
                    best.tool.name()
                ),
            )?;
        }
        Ok(comparison)
    }

    fn passed_entrance_test(&self, tool: ToolId, model: Option<&str>) -> Result<bool> {
        let results: Vec<TestResult> = self.store.load(INTERVIEWS)?;
        Ok(results
            .iter()
            .any(|r| r.tool == tool && r.model.as_deref() == model && r.passed))
    }

    /// Every entrance test result so far, the latest for each model.
    pub fn entrance_results(&self) -> Result<Vec<TestResult>> {
        self.store.load(INTERVIEWS)
    }

    /// Gives a model the entrance test and scores its answer. A tool that
    /// gives no answer is a failed test the customer should see, not a
    /// failure of the app.
    pub fn entrance_test(&self, tool: ToolId, model: Option<String>) -> Result<TestResult> {
        let model = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());
        let workdir = self.store.dir().join("probe");
        std::fs::create_dir_all(&workdir)?;
        let (named, service, profile) = self.reach(tool, model.clone())?;
        // A name the customer typed may be the maker's name for the model
        // and not the one the tool accepts, so the tool's own way of
        // writing it is tried when it turns the typed one away.
        let typed = service.is_none() && profile.is_none();
        let names: Vec<Option<String>> = match &named {
            Some(name) if typed => tools::model_names(tool, name)
                .into_iter()
                .map(Some)
                .collect(),
            _ => vec![named],
        };
        let mut request = SessionRequest {
            prompt: interview::ENTRANCE_TEST.to_string(),
            role_card: None,
            workdir,
            model: None,
            write_access: false,
            network: false,
            service,
            profile,
            timeout: TEST_TIMEOUT,
        };

        let started = std::time::Instant::now();
        let mut model = model;
        let mut outcome = Err(EngineError::Rule("no model name to try".into()));
        for (i, name) in names.iter().enumerate() {
            request.model = name.clone();
            outcome = (self.connectors)(tool).and_then(|c| c.run(&request));
            let unknown = matches!(outcome, Err(EngineError::UnknownModel { .. }));
            if !unknown {
                // The tool took this name, so it is the one to keep.
                if i > 0 {
                    model = name.clone();
                }
                break;
            }
        }
        if let Err(EngineError::UnknownModel { tool, .. }) = &outcome {
            // Say the name the customer typed, not the last one tried.
            outcome = Err(EngineError::UnknownModel {
                tool: tool.clone(),
                model: model.clone().unwrap_or_default(),
            });
        }
        let seconds = started.elapsed().as_secs_f64();
        let mut result = TestResult {
            tool,
            model,
            answered_by: None,
            at: crate::ids::now(),
            passed: false,
            checks: Vec::new(),
            seconds,
            usage: Usage::default(),
            problem: None,
            needs_update: matches!(outcome, Err(EngineError::ToolTooOld { .. })),
        };
        match outcome {
            Ok(session) => {
                self.record_usage(tool, None, session.usage, session.cost_usd)?;
                let (checks, passed) = interview::score(&session.text);
                result.checks = checks;
                result.passed = passed;
                result.answered_by = session.model;
                result.usage = session.usage;
            }
            Err(
                e @ (EngineError::ToolMissing { .. }
                | EngineError::Timeout { .. }
                | EngineError::ToolFailed { .. }
                | EngineError::UnknownModel { .. }
                | EngineError::ToolTooOld { .. }
                | EngineError::BadOutput { .. }),
            ) => result.problem = Some(e.to_string()),
            Err(e) => return Err(e),
        }

        let _guard = self.lock();
        let mut results: Vec<TestResult> = self.store.load(INTERVIEWS)?;
        results.retain(|r| !(r.tool == result.tool && r.model == result.model));
        results.push(result.clone());
        self.store.save(INTERVIEWS, &results)?;
        Ok(result)
    }

    /// Finds the program behind a command the customer wants to add, or
    /// says why it cannot be added. Runs no session, so it is asked before
    /// any model is.
    pub fn profile_command(&self, command: &str) -> Result<PathBuf> {
        let command = command.trim();
        let program = tools::process::find_command(command).ok_or_else(|| {
            EngineError::Rule(tools::known::not_found(
                command,
                &tools::known::installed_programs(),
            ))
        })?;
        let stem = program
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if let Some(known) = ToolId::ALL.into_iter().find(|t| t.command() == stem) {
            return Err(EngineError::Rule(format!(
                "OmniForge already knows {}. Choose it in the list above",
                known.name()
            )));
        }
        Ok(program)
    }

    /// Looks for the tools the app knows by name but has no connector
    /// for. Runs no session.
    pub fn known_tools(&self) -> Vec<tools::known::KnownTool> {
        tools::known::look()
    }

    /// Opens a window that installs, signs in to or updates a known tool
    /// with its maker's own command.
    pub fn open_known(&self, id: &str, action: tools::known::Action) -> Result<tools::Opened> {
        let (opened, child) = tools::known::open(id, action)?;
        self.windows
            .lock()
            .expect("windows lock")
            .insert(id.to_string(), child);
        Ok(opened)
    }

    /// Whether the window last opened for a known tool is still open.
    pub fn known_window_open(&self, id: &str) -> bool {
        self.window_open(id)
    }

    fn window_open(&self, key: &str) -> bool {
        let mut windows = self.windows.lock().expect("windows lock");
        let open = match windows.get_mut(key) {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        };
        if !open {
            windows.remove(key);
        }
        open
    }

    /// Every tool on this PC with its version, the newest one its maker
    /// publishes and how it is updated. Asks npm, which takes a few
    /// seconds. Runs no session.
    pub fn updates(&self) -> Vec<tools::update::Update> {
        tools::update::check()
    }

    /// Opens a window that updates a tool with its maker's own command.
    /// `id` is a built-in tool's id or a known tool's.
    pub fn open_tool_update(&self, id: &str) -> Result<tools::Opened> {
        let (opened, child) = tools::update::open(id)?;
        self.windows
            .lock()
            .expect("windows lock")
            .insert(format!("update:{id}"), child);
        Ok(opened)
    }

    /// Whether the update window last opened for a tool is still open.
    pub fn update_window_open(&self, id: &str) -> bool {
        self.window_open(&format!("update:{id}"))
    }

    /// Opens a window that updates a built-in tool, for one that said it
    /// is too old for a model.
    pub fn open_update(&self, tool: ToolId) -> Result<tools::Opened> {
        self.open_tool_update(&format!("{tool:?}"))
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
        let outcome = self
            .reach(tool, model.filter(|m| !m.trim().is_empty()))
            .and_then(|(named, service, profile)| {
                let request = SessionRequest {
                    prompt: PROBE_PROMPT.to_string(),
                    role_card: None,
                    workdir,
                    model: named,
                    write_access: false,
                    network: false,
                    service,
                    profile,
                    timeout: PROBE_TIMEOUT,
                };
                (self.connectors)(tool)?.run(&request)
            });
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
                e @ (EngineError::Rule(_)
                | EngineError::ToolMissing { .. }
                | EngineError::Timeout { .. }
                | EngineError::ToolFailed { .. }
                | EngineError::UnknownModel { .. }
                | EngineError::ToolTooOld { .. }
                | EngineError::BadOutput { .. }),
            ) => Ok(ProbeResult {
                tool,
                answered: false,
                message: match &e {
                    // A refusal by a rule is already a sentence for the customer.
                    EngineError::Rule(why) => why.clone(),
                    other => other.to_string(),
                },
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

        let chat: Chat = self.store.load(CHAT)?;
        // With a plan drafted, the customer will talk about it, so the
        // product owner gets it to read.
        let mut prompt = String::new();
        if let Some(plan) = self.store.load::<Option<Plan>>(PLAN)? {
            prompt.push_str(
                "The plan as it stands, for you to refer to. You cannot change it from this conversation: the customer asks for a new draft on the Plan screen.\n\n",
            );
            prompt.push_str(&serde_json::to_string_pretty(&plan)?);
            prompt.push_str("\n\n");
        }
        prompt.push_str(&chat.prompt_for(message, CHAT_CONTEXT_TURNS));
        let (result, tool, seat, _) =
            self.owner_session(prompt, "Answering the customer", CHAT_TIMEOUT)?;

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
        self.record_usage(tool, Some(&seat), result.usage, result.cost_usd)?;
        Ok(turn)
    }

    /// Runs one session of the product owner seat and marks the seat as
    /// working while it runs. Returns the result, the tool, the seat id and
    /// the model chosen for the seat.
    fn owner_session(
        &self,
        prompt: String,
        doing: &str,
        timeout: Duration,
    ) -> Result<(crate::tools::SessionResult, ToolId, String, Option<String>)> {
        let (state, org) = {
            let _guard = self.lock();
            let mut state: SetupState = self.store.load(SETUP)?;
            state.normalise();
            (state, self.store.load::<Org>(ORG)?)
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

        // The product owner reads the workspace but does not change it. A
        // tool known only through a profile cannot be held to that, so it
        // works in the app's own folder and never sees the workspace.
        let workdir = match state.workspace.as_deref() {
            Some(dir) if tool != ToolId::Other && std::path::Path::new(dir).is_dir() => {
                PathBuf::from(dir)
            }
            _ => {
                let own = self.store.dir().join("probe");
                std::fs::create_dir_all(&own)?;
                own
            }
        };
        let (named, service, profile) = self.reach(tool, seat.model.clone())?;
        let request = SessionRequest {
            prompt,
            role_card: rolecards::starter(Role::ProductOwner).map(str::to_string),
            workdir,
            model: named,
            write_access: false,
            network: false,
            service,
            profile,
            timeout,
        };

        let _working = self.begin_work(&seat.id, seat.role, doing)?;
        let result = (self.connectors)(tool)?.run(&request)?;
        Ok((result, tool, seat.id.clone(), seat.model.clone()))
    }

    /// Marks a seat as working until the returned value is dropped. A seat
    /// does one thing at a time, so a second task is refused while the
    /// first one runs.
    fn begin_work(&self, seat: &str, role: Role, doing: &str) -> Result<Working<'_>> {
        let mut working = self.working.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(busy_with) = working.get(seat) {
            return Err(EngineError::Rule(format!(
                "the {} is busy ({}). Wait until that is done",
                role.title().to_lowercase(),
                busy_with.to_lowercase()
            )));
        }
        working.insert(seat.to_string(), doing.to_string());
        Ok(Working {
            engine: self,
            seat: seat.to_string(),
        })
    }

    /// Adds an event to the activity the live view shows. Must be called
    /// with the write lock held.
    fn note(&self, seat: Option<&str>, text: String) -> Result<()> {
        let mut events: Vec<Event> = self.store.load(ACTIVITY)?;
        events.push(Event {
            at: crate::ids::now(),
            seat: seat.map(str::to_string),
            text,
        });
        let extra = events.len().saturating_sub(ACTIVITY_KEPT);
        events.drain(..extra);
        self.store.save(ACTIVITY, &events)
    }

    // ---- the plan ----------------------------------------------------------

    /// The plan as it stands, if one has been drafted.
    pub fn plan(&self) -> Result<Option<Plan>> {
        self.store.load(PLAN)
    }

    /// Has the product owner draft the plan from the conversation, or
    /// redraft it with the changes the customer asks for. A new draft has
    /// to be approved again.
    pub fn plan_draft(&self, changes: Option<&str>) -> Result<Plan> {
        let drafted = self.draft_plan(changes);
        // A draft can fail while the customer is on another screen, so the
        // reason goes into the activity as well. A refusal by a rule ran no
        // session and is only answered.
        if let Err(e) = &drafted
            && !matches!(e, EngineError::Rule(_) | EngineError::SetupIncomplete(_))
        {
            let _guard = self.lock();
            self.note(
                None,
                format!("The product owner could not draft the plan: {e}"),
            )?;
        }
        drafted
    }

    fn draft_plan(&self, changes: Option<&str>) -> Result<Plan> {
        let changes = changes.map(str::trim).filter(|c| !c.is_empty());
        let chat: Chat = self.store.load(CHAT)?;
        let current: Option<Plan> = self.store.load(PLAN)?;
        if chat.turns.is_empty() && current.is_none() {
            return Err(EngineError::Rule(
                "tell the product owner what you want to build first".into(),
            ));
        }
        let current_json = match &current {
            Some(plan) => Some(serde_json::to_string_pretty(plan)?),
            None => None,
        };
        let version = current.as_ref().map_or(1, |p| p.version + 1);

        let (result, tool, seat, model) = self.owner_session(
            rolecards::plan_request(
                &chat.transcript(CHAT_CONTEXT_TURNS),
                current_json.as_deref(),
                changes,
            ),
            if changes.is_some() {
                "Redrafting the plan"
            } else {
                "Drafting the plan"
            },
            PLAN_TIMEOUT,
        )?;
        self.record_usage(tool, Some(&seat), result.usage, result.cost_usd)?;

        let drafted_by = match result.model.as_deref().or(model.as_deref()) {
            Some(model) => format!("{}, {model}", tool.name()),
            None => tool.name().to_string(),
        };
        let plan = Plan::from_answer(&result.text, version, &drafted_by, current.as_ref())?;

        let _guard = self.lock();
        if let Some(changes) = changes {
            // What the customer asked for belongs to the conversation.
            let mut chat: Chat = self.store.load(CHAT)?;
            chat.push_customer(&format!("About the plan: {changes}"));
            chat.push_product_owner(
                &format!("I have redrafted the plan. It is now version {version}."),
                tool,
                result.usage,
            );
            self.store.save(CHAT, &chat)?;
        }
        self.store.save(PLAN, &Some(plan.clone()))?;
        self.note(
            Some(&seat),
            format!("The product owner drafted plan version {version}"),
        )?;
        Ok(plan)
    }

    /// Records the customer's approval of one part of the plan. With all
    /// three parts approved, the plan is saved to the repository and the
    /// product owner recruits the first seats.
    pub fn plan_approve(&self, part: Part) -> Result<Plan> {
        {
            let _guard = self.lock();
            let mut plan: Plan = self
                .store
                .load::<Option<Plan>>(PLAN)?
                .ok_or_else(|| EngineError::NotFound("a plan to approve".into()))?;
            if !plan.approved.contains_key(&part) {
                plan.approve(part);
                self.store.save(PLAN, &Some(plan.clone()))?;
                self.note(
                    None,
                    format!("You approved: {}", part.title().to_lowercase()),
                )?;
            }
            if !plan.fully_approved() || plan.saved.as_ref().is_some_and(|s| !s.commit.is_empty()) {
                return Ok(plan);
            }
        }
        self.plan_save()
    }

    /// Saves the approved plan as records in the product's repository. Can
    /// be called again when sending to GitHub did not work.
    pub fn plan_save(&self) -> Result<Plan> {
        let (mut plan, state, chat) = {
            let _guard = self.lock();
            let plan: Plan = self
                .store
                .load::<Option<Plan>>(PLAN)?
                .ok_or_else(|| EngineError::NotFound("a plan to save".into()))?;
            let mut state: SetupState = self.store.load(SETUP)?;
            state.normalise();
            (plan, state, self.store.load::<Chat>(CHAT)?)
        };
        if !plan.fully_approved() {
            return Err(EngineError::Rule(
                "the plan is saved once all three parts are approved".into(),
            ));
        }

        let saved = self.write_records(&plan, &state, &chat);
        let first_save = plan.saved.as_ref().is_none_or(|s| s.commit.is_empty());
        plan.saved = Some(saved);

        let _guard = self.lock();
        self.store.save(PLAN, &Some(plan.clone()))?;
        let saved = plan.saved.as_ref().expect("just set");
        if !saved.commit.is_empty() {
            self.note(
                None,
                if saved.on_github {
                    format!("Plan version {} was saved to the repository", plan.version)
                } else {
                    format!("Plan version {} was saved on this PC", plan.version)
                },
            )?;
            if first_save {
                self.recruit_for(&plan)?;
            }
        }
        Ok(plan)
    }

    /// Writes the plan's records into the workspace, commits them and sends
    /// them to the repository. Problems are returned as part of the result,
    /// so the customer sees how far it got.
    fn write_records(&self, plan: &Plan, state: &SetupState, chat: &Chat) -> Saved {
        let not_saved = |problem: String| Saved {
            commit: String::new(),
            on_github: false,
            problem: Some(problem),
        };
        let (Some(workspace), Some(repository)) = (
            state.workspace.as_deref().map(PathBuf::from),
            self.git_remote.as_deref().or(state.repository.as_deref()),
        ) else {
            return not_saved("the repository or the workspace folder is not set".into());
        };

        let commit = repo::prepare_workspace(&workspace, repository)
            .and_then(|()| repo::identity(&workspace))
            .and_then(|customer| {
                repo::commit_files(
                    &workspace,
                    &plan.files(chat, &customer),
                    &format!("Plan version {} approved by the customer", plan.version),
                )
            });
        let commit = match commit {
            Ok(commit) => commit,
            Err(e) => return not_saved(e.to_string()),
        };

        if self.keep_records_local {
            return Saved {
                commit,
                on_github: false,
                problem: Some("this run keeps its records on this PC".into()),
            };
        }
        match repo::push(&workspace) {
            Ok(()) => Saved {
                commit,
                on_github: true,
                problem: None,
            },
            Err(e) => Saved {
                commit,
                on_github: false,
                problem: Some(e.to_string()),
            },
        }
    }

    /// The product owner recruits the seats the approved plan needs first:
    /// the system architect, and a feature owner for each feature of the
    /// first stage. Must be called with the write lock held.
    fn recruit_for(&self, plan: &Plan) -> Result<()> {
        let mut org: Org = self.store.load(ORG)?;
        let Some(owner) = org.product_owner().map(|s| s.id.clone()) else {
            return Ok(());
        };
        // A feature owner belongs to its feature by the feature's id, so a
        // renamed feature keeps its seat.
        for feature in &plan.features {
            let scope = format!("{} {}", feature.id, feature.name);
            let belongs = format!("{} ", feature.id);
            for seat in &mut org.seats {
                if seat.role == Role::FeatureOwner
                    && seat.scope.starts_with(&belongs)
                    && seat.scope != scope
                {
                    seat.scope = scope.clone();
                }
            }
        }

        let mut wanted = vec![(Role::SystemArchitect, "product".to_string())];
        for id in plan
            .rollout
            .first()
            .map(|s| s.features.as_slice())
            .unwrap_or_default()
        {
            if let Some(feature) = plan.feature(id) {
                wanted.push((
                    Role::FeatureOwner,
                    format!("{} {}", feature.id, feature.name),
                ));
            }
        }
        for (role, scope) in wanted {
            let before = org.seats.len();
            let seat = org.recruit(&owner, role, &scope)?.id.clone();
            if org.seats.len() > before {
                self.note(
                    Some(&seat),
                    format!(
                        "The product owner recruited the {} for {scope}",
                        role.title().to_lowercase()
                    ),
                )?;
            }
        }
        self.store.save(ORG, &org)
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

        let working = self
            .working
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let seats = org
            .seats
            .iter()
            .map(|seat| seat_view(seat, working.get(&seat.id).cloned()))
            .collect();
        let mut activity: Vec<Event> = self.store.load(ACTIVITY)?;
        activity.reverse();
        activity.truncate(40);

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
            activity,
            industry: self
                .store
                .load::<Option<Plan>>(PLAN)?
                .filter(|p| p.approved.contains_key(&Part::Rules))
                .map(|p| p.industry),
        })
    }
}

fn seat_view(seat: &Seat, working_on: Option<String>) -> SeatView {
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
        recruited_by: seat.upstream.clone(),
        working_on,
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
                models: ["big", "small"]
                    .into_iter()
                    .map(|id| crate::tools::ModelInfo {
                        id: id.to_string(),
                        name: format!("{} {id}", self.tool.name()),
                        description: None,
                        is_default: id == "small",
                    })
                    .collect(),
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
            // Like a real tool, the stand-in knows a model only the way
            // the tool writes it, and one model needs a newer tool.
            if let Some(model) = &request.model {
                if model.contains(' ') {
                    return Err(EngineError::UnknownModel {
                        tool: self.tool.name().to_string(),
                        model: model.clone(),
                    });
                }
                if model == "claude-newest-9-9" {
                    return Err(EngineError::ToolTooOld {
                        tool: self.tool.name().to_string(),
                        message:
                            "Version 1.0 does not support this model; version 2.0 or newer is required"
                                .into(),
                    });
                }
            }
            if let Some(message) = &self.fail_with {
                return Err(EngineError::ToolFailed {
                    tool: self.tool.name().to_string(),
                    message: message.clone(),
                });
            }
            // ---- the seats that build a stage
            if request.prompt.starts_with("Split one stage") {
                assert!(!request.write_access, "the architect only reads");
                return Ok(SessionResult {
                    text: r#"{"design": "Plain text files and a shell script.", "test_command": "sh test.sh",
                        "needs_network": true, "network_why": "To fetch the test runner.", "commands": ["sh"],
                        "packages": [
                          {"title": "Store", "component": "core", "features": [], "build": "Keep tasks in a file.", "done_when": ["A task is kept."]},
                          {"title": "Command", "component": "cli", "features": [], "build": "The add command.", "done_when": ["add works."]}]}"#
                        .to_string(),
                    session_id: None,
                    model: request.model.clone(),
                    usage: Usage::default(),
                    cost_usd: None,
                });
            }
            let package = request
                .prompt
                .split("Work package ")
                .nth(1)
                .and_then(|rest| rest.split(':').next())
                .unwrap_or_default()
                .to_string();
            if request.prompt.starts_with("Write one work package") {
                assert!(request.write_access, "the developer writes");
                // The work: one file per package. Sent back, it is put right.
                let fixed = request.prompt.contains("the verifier sent it back");
                std::fs::write(
                    request.workdir.join(format!("{package}.txt")),
                    if fixed { "work, fixed\n" } else { "work\n" },
                )
                .unwrap();
                return Ok(SessionResult {
                    text: format!(
                        r#"Done. {{"summary": "Wrote {package}.", "tests_passed": true, "open": ""}}"#
                    ),
                    session_id: None,
                    model: request.model.clone(),
                    usage: Usage::default(),
                    cost_usd: None,
                });
            }
            if request.prompt.starts_with("Check one work package") {
                // A checking seat that leaves something behind.
                std::fs::write(request.workdir.join("verifier-scratch.tmp"), "x").unwrap();
                let work = std::fs::read_to_string(request.workdir.join(format!("{package}.txt")))
                    .unwrap_or_default();
                if request.prompt.contains(": Hopeless") {
                    return Ok(SessionResult {
                        text: r#"{"passed": false, "findings": ["It cannot work."]}"#.to_string(),
                        session_id: None,
                        model: request.model.clone(),
                        usage: Usage::default(),
                        cost_usd: None,
                    });
                }
                // The second package is sent back once.
                let passed = package != "S1-P2" || work.contains("fixed");
                return Ok(SessionResult {
                    text: if passed {
                        r#"{"passed": true, "findings": []}"#.to_string()
                    } else {
                        r#"{"passed": false, "findings": ["The empty task is not handled."]}"#
                            .to_string()
                    },
                    session_id: None,
                    model: request.model.clone(),
                    usage: Usage::default(),
                    cost_usd: None,
                });
            }
            if request.prompt.starts_with("Check a product against") {
                let verdicts: Vec<String> = request
                    .prompt
                    .lines()
                    .filter_map(|l| l.trim().strip_prefix("- F-"))
                    .filter_map(|l| l.split(':').next())
                    .map(|id| format!(r#"{{"id": "F-{id}", "met": true, "evidence": "Ran it."}}"#))
                    .collect();
                return Ok(SessionResult {
                    text: format!(r#"{{"examples": [{}]}}"#, verdicts.join(",")),
                    session_id: None,
                    model: request.model.clone(),
                    usage: Usage::default(),
                    cost_usd: None,
                });
            }
            Ok(SessionResult {
                text: if request.prompt.contains("This is a short test") {
                    interview::GOOD_ANSWER.to_string()
                } else if request.prompt.starts_with("A command-line AI agent tool") {
                    r#"{"name": "Git Tool", "args": ["ask", "--json"], "model_args": ["--model", "{model}"],
                        "prompt": "stdin", "output": {"kind": "json", "answer": "reply"}, "models": ["fast"]}"#
                        .to_string()
                } else if request.prompt.starts_with("Use web search.") {
                    // One real choice per tool, and one that is made up.
                    r#"{"choices": [
                        {"tool": "Claude Code", "model": "big", "why": "Newest.", "source": "https://one.example/models"},
                        {"tool": "Codex", "model": "big", "why": "Most capable.", "source": "https://two.example/models"},
                        {"tool": "Codex", "model": "huge", "why": "Made up.", "source": ""}],
                      "missing": [{"maker": "Third Maker", "model": "Giant 9", "why": "No tool here offers it."}]}"#
                        .to_string()
                } else if request.prompt.starts_with("Write one task to compare") {
                    r#"{"task": "Plan a release.", "guide": ["1", "2", "3", "4", "5", "6", "7", "8"]}"#
                        .to_string()
                } else if request.prompt.starts_with("Mark the answers below") {
                    // Marks an answer "answer N" with N points, whatever
                    // letter it stands under.
                    let marks: Vec<String> = request
                        .prompt
                        .split("\nAnswer ")
                        .skip(1)
                        .filter(|part| part.as_bytes().get(1) == Some(&b':'))
                        .map(|part| {
                            let (letter, text) = part.split_once(":\n").unwrap();
                            let points: usize =
                                text.trim().trim_start_matches("answer ").parse().unwrap();
                            let met: Vec<&str> = (0..8)
                                .map(|i| if i < points { "true" } else { "false" })
                                .collect();
                            format!(
                                r#"{{"answer": "{letter}", "met": [{}], "note": "{points} met."}}"#,
                                met.join(",")
                            )
                        })
                        .collect();
                    format!(r#"{{"marks": [{}]}}"#, marks.join(","))
                } else if request.prompt.contains("Write the plan for this product") {
                    PLAN_ANSWER.to_string()
                } else {
                    format!("answer {}", self.seen.lock().unwrap().len())
                },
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

    /// A plan as a product owner would write it.
    const PLAN_ANSWER: &str = r#"```json
{"summary": "A to-do list for the command line.",
 "industry": {"name": "General software", "why": "A personal tool."},
 "features": [
   {"name": "Add a task", "description": "Save a task.", "stage": 1, "examples": ["add saves the task"]},
   {"name": "List tasks", "description": "Show tasks.", "stage": 2, "examples": ["list shows the task"]}
 ],
 "rules": ["One local file."]}
```"#;

    fn run_git(args: &[&str]) {
        let done = std::process::Command::new("git")
            .args(args)
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    /// Gives the fixture a repository standing in for GitHub, and makes the
    /// workspace a copy of it with the customer's name set.
    fn with_repository(f: &mut Fixture) -> tempfile::TempDir {
        let remote = tempfile::tempdir().unwrap();
        let url = remote.path().display().to_string();
        let workspace = f.workspace.path().display().to_string();
        run_git(&["init", "--bare", "-q", &url]);
        run_git(&["clone", "-q", &url, &workspace]);
        run_git(&["-C", &workspace, "config", "user.name", "A Customer"]);
        run_git(&[
            "-C",
            &workspace,
            "config",
            "user.email",
            "customer@example.com",
        ]);
        f.engine.git_remote = Some(url);
        f.engine.keep_records_local = false;
        remote
    }

    /// The files a fresh copy of the repository holds.
    fn files_in(remote: &tempfile::TempDir) -> Vec<String> {
        let copy = tempfile::tempdir().unwrap();
        let target = copy.path().display().to_string();
        run_git(&["clone", "-q", &remote.path().display().to_string(), &target]);
        // The records keep their line endings on every PC.
        if let Ok(page) = std::fs::read_to_string(copy.path().join("product/rules.md")) {
            assert!(!page.contains('\r'), "{page:?}");
        }
        let listed = std::process::Command::new("git")
            .args(["-C", &target, "ls-files"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .map(str::to_string)
            .collect()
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
        // The product owner's model passed the entrance test earlier.
        let passed = TestResult {
            tool: ToolId::ClaudeCode,
            model: Some("frontier".into()),
            answered_by: None,
            at: 1,
            passed: true,
            checks: Vec::new(),
            seconds: 1.0,
            usage: Usage::default(),
            problem: None,
            needs_update: false,
        };
        f.engine.store.save(INTERVIEWS, &vec![passed]).unwrap();
        f.engine.finish_setup().unwrap();
    }

    #[test]
    fn the_product_owners_model_must_pass_the_entrance_test() {
        let f = fixture(None);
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
        let view = f.engine.save_setup(state.clone()).unwrap();
        assert_eq!(view.problems.len(), 1);
        assert!(view.problems[0].contains("has not passed the entrance test"));
        assert!(f.engine.finish_setup().is_err());

        // A pass for another model does not count.
        assert!(
            f.engine
                .entrance_test(ToolId::ClaudeCode, None)
                .unwrap()
                .passed
        );
        assert!(f.engine.finish_setup().is_err());

        let result = f
            .engine
            .entrance_test(ToolId::ClaudeCode, Some(" frontier ".into()))
            .unwrap();
        assert!(result.passed);
        assert_eq!(result.checks.len(), 8);
        assert_eq!(result.answered_by.as_deref(), Some("fake-model"));
        assert!(!f.seen.lock().unwrap()[1].write_access);
        f.engine.finish_setup().unwrap();
        assert_eq!(f.engine.entrance_results().unwrap().len(), 2);
    }

    #[test]
    fn a_typed_model_name_is_found_as_the_tool_writes_it() {
        let f = fixture(None);
        let result = f
            .engine
            .entrance_test(ToolId::ClaudeCode, Some("Frontier 5.2".into()))
            .unwrap();
        assert!(result.passed, "{:?}", result.problem);
        // The result stands under the name the tool accepted.
        assert_eq!(result.model.as_deref(), Some("claude-frontier-5-2"));
        let asked: Vec<Option<String>> = f
            .seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.model.clone())
            .collect();
        assert_eq!(
            asked,
            [
                Some("Frontier 5.2".to_string()),
                Some("claude-frontier-5-2".to_string())
            ]
        );
        assert!(
            f.engine
                .passed_entrance_test(ToolId::ClaudeCode, Some("claude-frontier-5-2"))
                .unwrap()
        );
    }

    #[test]
    fn a_tool_too_old_for_the_model_asks_for_an_update() {
        let f = fixture(None);
        let result = f
            .engine
            .entrance_test(ToolId::ClaudeCode, Some("Newest 9.9".into()))
            .unwrap();
        assert!(!result.passed);
        assert!(result.needs_update);
        assert_eq!(result.model.as_deref(), Some("claude-newest-9-9"));
        assert_eq!(
            result.problem.as_deref(),
            Some(
                "Version 1.0 does not support this model; version 2.0 or newer is required. Update Claude Code, then test again"
            )
        );
    }

    #[test]
    fn a_model_name_no_spelling_fits_is_said_as_it_was_typed() {
        let f = fixture(None);
        // A tool that lists its models gets no second spelling.
        let result = f
            .engine
            .entrance_test(ToolId::Codex, Some("No Such Model".into()))
            .unwrap();
        assert!(!result.passed && !result.needs_update);
        assert_eq!(result.model.as_deref(), Some("No Such Model"));
        assert_eq!(
            result.problem.as_deref(),
            Some(
                "Codex does not know a model named No Such Model, or your plan does not include it"
            )
        );
    }

    fn with_service(f: &Fixture, key_variable: Option<&str>) {
        let mut state = f.engine.setup().unwrap().state;
        for plan in &mut state.plans {
            plan.enabled = plan.tool == ToolId::Codex;
        }
        state.services.push(crate::setup::Service {
            id: String::new(),
            name: "Open Router".into(),
            base_url: "https://router.example/api/v1/".into(),
            key_variable: key_variable.map(str::to_string),
            models: vec![" maker/big ".into(), "maker/big".into()],
            billing: crate::cost::Billing::PayPerUse,
            price: None,
        });
        f.engine.save_setup(state).unwrap();
    }

    #[test]
    fn a_service_is_reached_through_codex_by_the_name_of_its_key_variable() {
        let f = fixture(None);
        // PATH is set wherever tests run; it stands in for a key variable.
        with_service(&f, Some("PATH"));
        let service = f.engine.setup().unwrap().state.services[0].clone();
        assert_eq!(service.id, "open_router");
        assert_eq!(service.base_url, "https://router.example/api/v1");
        assert_eq!(service.models, ["maker/big"]);

        let probe = f
            .engine
            .probe(ToolId::Codex, Some("open_router::maker/big".into()))
            .unwrap();
        assert!(probe.answered, "{}", probe.message);
        let seen = f.seen.lock().unwrap();
        assert_eq!(seen[0].model.as_deref(), Some("maker/big"));
        let access = seen[0].service.clone().unwrap();
        assert_eq!(access.id, "open_router");
        assert_eq!(access.key_variable.as_deref(), Some("PATH"));
        // What is handed to the tool names the variable and holds no value.
        let handed = crate::tools::codex::arguments(&seen[0]).join(" ");
        assert!(handed.contains("model_providers.open_router.env_key=\"PATH\""));
        assert!(!handed.contains(&std::env::var("PATH").unwrap()));
    }

    #[test]
    fn a_service_cannot_be_used_without_its_key_variable_or_through_another_tool() {
        let f = fixture(None);
        with_service(&f, Some("OMNIFORGE_NO_SUCH_VARIABLE"));
        let model = Some("open_router::maker/big".to_string());

        let probe = f.engine.probe(ToolId::Codex, model.clone()).unwrap();
        assert!(!probe.answered);
        assert!(
            probe.message.contains("OMNIFORGE_NO_SUCH_VARIABLE"),
            "{}",
            probe.message
        );
        assert!(probe.message.contains("is not set for OmniForge"));

        let other = f.engine.probe(ToolId::ClaudeCode, model).unwrap();
        assert!(
            other.message.contains("Codex and OpenCode can"),
            "{}",
            other.message
        );
        let unknown = f
            .engine
            .probe(ToolId::Codex, Some("nowhere::m".into()))
            .unwrap();
        assert!(
            unknown
                .message
                .contains("the service nowhere is not set up")
        );
        assert!(f.seen.lock().unwrap().is_empty(), "no session was started");
    }

    #[test]
    fn a_service_must_be_described_properly() {
        let f = fixture(None);
        let mut state = f.engine.setup().unwrap().state;
        state.services.push(crate::setup::Service {
            id: "openai".into(),
            name: "My gateway".into(),
            base_url: "gateway.example".into(),
            key_variable: Some("sk-secret-123".into()),
            models: vec![],
            billing: crate::cost::Billing::PayPerUse,
            price: None,
        });
        let problems = f.engine.save_setup(state).unwrap().problems.join(" | ");
        assert!(problems.contains("needs another short name"), "{problems}");
        assert!(problems.contains("starting with https:// or http://"));
        assert!(problems.contains("Enter the variable's name, not the key"));
        assert!(problems.contains("needs at least one model"));
        assert!(problems.contains("reached through Codex or OpenCode"));
    }

    #[test]
    fn the_strongest_model_is_searched_for_and_compared_blind() {
        let f = fixture(None);
        complete_setup(&f);
        // A second subscription, and both tools have reported their models.
        let mut state = f.engine.setup().unwrap().state;
        for plan in &mut state.plans {
            plan.enabled = matches!(plan.tool, ToolId::ClaudeCode | ToolId::Codex);
        }
        f.engine.save_setup(state).unwrap();
        f.engine.discover(ToolId::ClaudeCode).unwrap();
        f.engine.discover(ToolId::Codex).unwrap();

        // A model that has not passed the entrance test may not search.
        let refused = f.engine.find_strongest(ToolId::Codex, Some("small".into()));
        assert!(
            refused
                .unwrap_err()
                .to_string()
                .contains("entrance test first")
        );

        let found = f
            .engine
            .find_strongest(ToolId::ClaudeCode, Some("frontier".into()))
            .unwrap();
        // The made-up model is gone; each real one took the entrance test.
        let names: Vec<&str> = found.contenders.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Claude Code big", "Codex big"]);
        assert!(found.contenders.iter().all(|c| c.passed_test));
        assert_eq!(found.task.as_deref(), Some("Plan a release."));
        assert_eq!(found.missing[0].model, "Giant 9");

        // Sessions: search, two entrance tests, the task, two answers
        // ("answer 5" and "answer 6"), the marking. The later answer has
        // more points, whatever letter it was shown under.
        let seen = f.seen.lock().unwrap();
        assert_eq!(seen.len(), 7);
        assert!(seen[0].prompt.contains("Tool: Codex\n- big: Codex big\n"));
        assert!(seen.iter().all(|r| !r.write_access));
        let marking = &seen[6].prompt;
        assert!(marking.contains("Answer A:") && marking.contains("Answer B:"));
        assert!(!marking.contains("Codex") && !marking.contains("Claude"));
        drop(seen);
        assert_eq!(found.contenders[0].points, Some(5));
        assert_eq!(found.contenders[1].points, Some(6));
        assert_eq!(found.proposed, Some(1));
        assert_eq!(found.searched_by, "Claude Code, frontier");
        assert_eq!(f.engine.strongest().unwrap(), Some(found));

        // The proposed model has passed the entrance test, so it can be
        // made product owner straight away.
        let mut state = f.engine.setup().unwrap().state;
        state.product_owner = Some(ProductOwnerChoice {
            tool: ToolId::Codex,
            model: Some("big".into()),
        });
        assert!(f.engine.save_setup(state).unwrap().problems.is_empty());
    }

    #[test]
    fn a_tested_model_proposes_a_profile_from_a_tools_help_text() {
        let f = fixture(None);
        complete_setup(&f);
        let owner = Some("frontier".to_string());

        // Only a model that passed the entrance test may do this.
        let untested = f.engine.profile_propose("git", ToolId::Codex, None);
        assert!(
            untested
                .unwrap_err()
                .to_string()
                .contains("entrance test first")
        );
        let missing =
            f.engine
                .profile_propose("omniforge-no-such-tool", ToolId::ClaudeCode, owner.clone());
        assert!(
            missing
                .unwrap_err()
                .to_string()
                .contains("there is no command named omniforge-no-such-tool")
        );

        // git stands in for a tool with a help text.
        let profile = f
            .engine
            .profile_propose(" git ", ToolId::ClaudeCode, owner)
            .unwrap();
        assert_eq!(profile.id, "git_tool");
        assert_eq!(profile.command, "git");
        assert_eq!(profile.models, ["fast"]);
        {
            let seen = f.seen.lock().unwrap();
            assert!(seen[0].prompt.contains("The tool's command: git"));
            assert!(seen[0].prompt.contains("What `git --help` prints:"));
            assert!(!seen[0].write_access);
        }

        // Once the customer accepts it, it can hold the product owner seat
        // after the entrance test, and it never works in the workspace.
        let mut state = f.engine.setup().unwrap().state;
        state.profiles.push(profile);
        state.product_owner = Some(ProductOwnerChoice {
            tool: ToolId::Other,
            model: Some("git_tool::fast".into()),
        });
        let problems = f.engine.save_setup(state.clone()).unwrap().problems;
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("entrance test"));
        assert!(
            f.engine
                .entrance_test(ToolId::Other, Some("git_tool::fast".into()))
                .unwrap()
                .passed
        );
        f.engine.finish_setup().unwrap();
        f.engine.chat_send("hello").unwrap();
        let seen = f.seen.lock().unwrap();
        let last = seen.last().unwrap();
        assert_eq!(last.model.as_deref(), Some("fast"));
        assert_eq!(last.profile.as_ref().unwrap().id, "git_tool");
        assert_ne!(last.workdir, f.workspace.path());
        drop(seen);

        // A tool that was removed can no longer be the product owner.
        state.profiles.clear();
        let problems = f.engine.save_setup(state).unwrap().problems.join(" ");
        assert!(problems.contains("no longer among the tools you added"));
    }

    #[test]
    fn a_tool_that_gives_no_answer_fails_the_entrance_test() {
        let f = fixture(Some("limit reached"));
        let result = f.engine.entrance_test(ToolId::ClaudeCode, None).unwrap();
        assert!(!result.passed);
        assert!(result.checks.is_empty());
        assert!(result.problem.unwrap().contains("limit reached"));
        // A later pass replaces it.
        assert_eq!(f.engine.entrance_results().unwrap().len(), 1);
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
        assert_eq!(view.problems.len(), 2);
        assert!(view.problems[0].contains("Claude Code is not signed in"));
        assert!(view.problems[1].contains("has not passed the entrance test"));
        assert!(f.engine.finish_setup().is_err());
    }

    #[test]
    fn the_product_owner_drafts_a_plan_from_the_conversation() {
        let f = fixture(None);
        complete_setup(&f);
        assert!(
            f.engine.plan_draft(None).is_err(),
            "nothing to plan from yet"
        );
        f.engine.chat_send("I want a to-do list").unwrap();

        let plan = f.engine.plan_draft(None).unwrap();
        assert_eq!(plan.version, 1);
        assert_eq!(plan.features.len(), 2);
        assert_eq!(plan.drafted_by, "Claude Code, fake-model");
        assert_eq!(f.engine.plan().unwrap(), Some(plan));

        let seen = f.seen.lock().unwrap();
        assert!(seen[1].prompt.contains("Customer: I want a to-do list"));
        assert!(!seen[1].write_access);
        drop(seen);
        let snap = f.engine.snapshot().unwrap();
        assert!(snap.activity[0].text.contains("drafted plan version 1"));
    }

    #[test]
    fn a_failed_draft_is_told_in_the_activity_and_keeps_the_plan() {
        let f = fixture(Some("limit reached"));
        complete_setup(&f);
        // A conversation from before the tool's limit ran out.
        let mut chat = Chat::default();
        chat.push_customer("I want a to-do list");
        f.engine.store.save(CHAT, &chat).unwrap();

        assert!(f.engine.plan_draft(None).is_err());
        assert_eq!(f.engine.plan().unwrap(), None);
        let snap = f.engine.snapshot().unwrap();
        assert!(snap.activity[0].text.contains("could not draft the plan"));
        assert!(snap.activity[0].text.contains("limit reached"));
        assert_eq!(snap.seats[0].working_on, None);
    }

    #[test]
    fn approving_all_three_parts_saves_the_plan_and_recruits() {
        let mut f = fixture(None);
        complete_setup(&f);
        let remote = with_repository(&mut f);
        f.engine.chat_send("I want a to-do list").unwrap();
        f.engine.plan_draft(None).unwrap();

        f.engine.plan_approve(Part::Examples).unwrap();
        let plan = f.engine.plan_approve(Part::Rollout).unwrap();
        assert!(plan.saved.is_none(), "two approvals are not enough");
        assert_eq!(f.engine.snapshot().unwrap().seats.len(), 1);

        let plan = f.engine.plan_approve(Part::Rules).unwrap();
        let saved = plan.saved.unwrap();
        assert!(!saved.commit.is_empty());
        assert!(saved.on_github, "{:?}", saved.problem);
        let files = files_in(&remote);
        assert!(files.contains(&"product/requirements/features.md".to_string()));
        assert!(files.contains(&"product/records/approvals.md".to_string()));

        // The product owner recruits for the first stage only.
        let snap = f.engine.snapshot().unwrap();
        let owner = snap.seats[0].id.clone();
        let recruited: Vec<(String, String)> = snap.seats[1..]
            .iter()
            .map(|s| (s.role_title.clone(), s.scope.clone()))
            .collect();
        assert_eq!(
            recruited,
            [
                ("System architect".to_string(), "product".to_string()),
                ("Feature owner".to_string(), "F-001 Add a task".to_string()),
            ]
        );
        assert!(
            snap.seats[1..]
                .iter()
                .all(|s| s.recruited_by.as_ref() == Some(&owner))
        );
        assert!(
            snap.activity
                .iter()
                .any(|e| e.text.contains("recruited the system architect"))
        );

        // Saving again changes nothing and recruits no one twice.
        let again = f.engine.plan_save().unwrap().saved.unwrap();
        assert_eq!(again.commit, saved.commit);
        assert_eq!(f.engine.snapshot().unwrap().seats.len(), 3);
    }

    #[test]
    fn a_redraft_must_be_approved_again_and_keeps_the_customers_words() {
        let f = fixture(None);
        complete_setup(&f);
        f.engine.chat_send("I want a to-do list").unwrap();
        f.engine.plan_draft(None).unwrap();
        f.engine.plan_approve(Part::Examples).unwrap();

        let plan = f.engine.plan_draft(Some("  add due dates ")).unwrap();
        assert_eq!(plan.version, 2);
        assert!(plan.approved.is_empty());
        let chat = f.engine.chat_history().unwrap();
        let said = &chat.turns[chat.turns.len() - 2];
        assert_eq!(said.text, "About the plan: add due dates");
        {
            let seen = f.seen.lock().unwrap();
            let asked = &seen.last().unwrap().prompt;
            assert!(asked.contains("The plan as it stands now"));
            assert!(asked.ends_with("add due dates\n"));
        }

        // In the conversation the product owner has the plan to refer to.
        f.engine.chat_send("why is listing in stage 2?").unwrap();
        let seen = f.seen.lock().unwrap();
        let asked = &seen.last().unwrap().prompt;
        assert!(asked.starts_with("The plan as it stands, for you to refer to"));
        assert!(asked.contains("\"F-002\""));
        assert!(asked.ends_with("why is listing in stage 2?"));
    }

    /// A fixture with an approved, saved plan and Codex chosen beside
    /// Claude Code, so that there is a tool that may write.
    fn ready_to_build() -> (Fixture, tempfile::TempDir) {
        let mut f = fixture(None);
        complete_setup(&f);
        let mut state = f.engine.setup().unwrap().state;
        for plan in &mut state.plans {
            plan.enabled = matches!(plan.tool, ToolId::ClaudeCode | ToolId::Codex);
        }
        f.engine.save_setup(state).unwrap();
        let remote = with_repository(&mut f);
        f.engine.chat_send("I want a to-do list").unwrap();
        f.engine.plan_draft(None).unwrap();
        for part in Part::ALL {
            f.engine.plan_approve(part).unwrap();
        }
        (f, remote)
    }

    #[test]
    fn a_stage_is_split_approved_built_verified_and_merged() {
        use crate::build::Phase;
        use crate::work::WorkStatus;
        let (f, remote) = ready_to_build();

        // The team that is offered: the product owner's model splits the
        // stage, the tool that may write does the rest.
        let options = f.engine.build_options().unwrap();
        assert_eq!(options.problem, None);
        assert_eq!(options.stage, Some(1));
        assert_eq!(options.features, ["F-001 Add a task"]);
        assert_eq!(options.writers, [ToolId::Codex]);
        let roles: Vec<(Role, ToolId)> = options.team.iter().map(|m| (m.role, m.tool)).collect();
        assert_eq!(
            roles,
            [
                (Role::SystemArchitect, ToolId::ClaudeCode),
                (Role::Developer, ToolId::Codex),
                (Role::Verifier, ToolId::Codex),
                (Role::FeatureTester, ToolId::Codex),
            ]
        );

        // Planning writes nothing. Codex had not taken the entrance test,
        // so it takes it first.
        let planned = f.engine.build_plan(1, options.team.clone()).unwrap();
        assert_eq!(planned.phase, Phase::Planned);
        assert_eq!(planned.packages.len(), 2);
        assert!(planned.access.network);
        assert_eq!(planned.branch, "stage-1");
        assert!(f.engine.passed_entrance_test(ToolId::Codex, None).unwrap());
        assert_eq!(f.engine.snapshot().unwrap().work.queued, 0);
        // It cannot run before the customer approved it.
        let early = f.engine.build_run().unwrap();
        assert_eq!(early.phase, Phase::Failed);
        assert!(early.problem.unwrap().contains("has to be approved"));
        let planned = f.engine.build_plan(1, options.team.clone()).unwrap();
        assert_eq!(planned.phase, Phase::Planned);

        // One approval, with the network allowed.
        let approved = f.engine.build_approve(true).unwrap();
        assert_eq!(approved.phase, Phase::Building);
        assert_eq!(f.engine.snapshot().unwrap().work.queued, 2);
        let before = f.seen.lock().unwrap().len();

        let built = f.engine.build_run().unwrap();
        assert_eq!(built.phase, Phase::Done, "{:?}", built.problem);
        assert!(built.sent);
        assert!(built.all_examples_met());
        assert_eq!(built.examples[0].id, "F-001-A1");
        // The first package passed at once; the second was sent back once.
        assert_eq!(built.packages[0].attempts, 1);
        assert_eq!(built.packages[1].attempts, 2);
        assert!(
            built
                .packages
                .iter()
                .all(|p| p.status == WorkStatus::Merged)
        );
        assert!(built.packages[1].commit.is_some());
        assert_eq!(f.engine.snapshot().unwrap().work.merged, 2);

        // Who was asked, in order, and with what rights.
        let sessions: Vec<(bool, bool, String)> = f.seen.lock().unwrap()[before..]
            .iter()
            .map(|r| {
                (
                    r.write_access,
                    r.network,
                    r.prompt
                        .split_whitespace()
                        .take(3)
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            })
            .collect();
        let said: Vec<&str> = sessions.iter().map(|s| s.2.as_str()).collect();
        assert_eq!(
            said,
            [
                "Write one work",
                "Check one work",
                "Write one work",
                "Check one work",
                "Write one work",
                "Check one work",
                "Check a product",
            ]
        );
        assert!(
            sessions.iter().all(|s| s.0 && s.1),
            "held to the folder, network as approved"
        );
        // The developer was told what the verifier found.
        let rework = &f.seen.lock().unwrap()[before + 4];
        assert!(rework.prompt.contains("The empty task is not handled."));
        assert_eq!(
            rework.role_card.as_deref(),
            rolecards::starter(Role::Developer)
        );

        // The work is on the stage's branch in the repository, with its
        // record; what the checking seats left behind is not.
        let workspace = f.workspace.path();
        assert!(!workspace.join("verifier-scratch.tmp").exists());
        let on_branch = |file: &str| {
            std::process::Command::new("git")
                .args([
                    "-C",
                    &remote.path().display().to_string(),
                    "show",
                    &format!("stage-1:{file}"),
                ])
                .output()
                .unwrap()
        };
        assert!(on_branch("S1-P2.txt").status.success());
        let record =
            String::from_utf8_lossy(&on_branch("product/build/stage-1.md").stdout).to_string();
        assert!(
            record.contains("- Developer: Codex, its own choice of model"),
            "{record}"
        );
        assert!(record.contains("- Network for commands: allowed"));
        assert!(
            record.contains("- Verifier: The empty task is not handled.")
                || record.contains("Times written: 2")
        );
        assert!(
            record.contains("- F-001-A1 met: add saves the task Evidence: Ran it."),
            "{record}"
        );
        // The baseline does not hold the work until the customer merges.
        assert!(!files_in(&remote).contains(&"S1-P1.txt".to_string()));

        // The seats were taken on the way the method says.
        let seats = f.engine.snapshot().unwrap().seats;
        let roles: Vec<&str> = seats.iter().map(|s| s.role_title.as_str()).collect();
        for role in [
            "Software architect",
            "Developer",
            "Verifier",
            "Feature tester",
        ] {
            assert!(roles.contains(&role), "{roles:?}");
        }

        // The customer merges; the next stage is offered.
        let merged = f.engine.build_merge().unwrap();
        assert!(merged.merged.is_some());
        assert!(files_in(&remote).contains(&"S1-P1.txt".to_string()));
        assert!(f.engine.build_merge().is_err(), "merged once");
        let next = f.engine.build_options().unwrap();
        assert_eq!(next.stage, Some(2));
        assert_eq!(next.built.len(), 1);
    }

    #[test]
    fn a_stage_is_not_built_without_an_approved_plan_or_a_tool_that_may_write() {
        // No plan.
        let f = fixture(None);
        complete_setup(&f);
        let options = f.engine.build_options().unwrap();
        assert_eq!(options.stage, None);
        assert!(options.problem.unwrap().contains("no plan yet"));

        // A plan, but only Claude Code, which is not held to the folder.
        let mut f = fixture(None);
        complete_setup(&f);
        let _remote = with_repository(&mut f);
        f.engine.chat_send("I want a to-do list").unwrap();
        f.engine.plan_draft(None).unwrap();
        for part in Part::ALL {
            f.engine.plan_approve(part).unwrap();
        }
        let options = f.engine.build_options().unwrap();
        assert_eq!(options.stage, Some(1));
        assert!(
            options
                .problem
                .unwrap()
                .contains("needs Codex or Antigravity")
        );
        let team: Vec<crate::build::Member> = crate::build::TEAM
            .into_iter()
            .map(|role| crate::build::Member {
                role,
                tool: ToolId::ClaudeCode,
                model: Some("frontier".into()),
            })
            .collect();
        let refused = f.engine.build_plan(1, team).unwrap_err().to_string();
        assert!(refused.contains("held to the work folder"), "{refused}");
        assert!(f.engine.build_approve(false).is_err());
    }

    #[test]
    fn a_package_that_fails_twice_stops_the_stage_and_can_be_taken_up_again() {
        use crate::build::Phase;
        use crate::work::WorkStatus;
        let (f, _remote) = ready_to_build();
        let team = f.engine.build_options().unwrap().team;
        f.engine.build_plan(1, team).unwrap();
        // A package the stand-in verifier never passes.
        let mut b = f.engine.build().unwrap().unwrap();
        b.packages[0].title = "Hopeless store".into();
        f.engine.store.save(BUILD, &Some(b)).unwrap();
        f.engine.build_approve(false).unwrap();

        let stopped = f.engine.build_run().unwrap();
        assert_eq!(stopped.phase, Phase::Failed);
        assert!(
            stopped
                .problem
                .as_deref()
                .unwrap()
                .contains("S1-P1 did not pass verification in 2 tries"),
            "{:?}",
            stopped.problem
        );
        assert_eq!(stopped.packages[0].status, WorkStatus::Failed);
        assert_eq!(stopped.packages[0].attempts, 2);
        assert_eq!(stopped.packages[0].findings, ["It cannot work."]);
        // The second package was never begun, and nothing was tested.
        assert_eq!(stopped.packages[1].status, WorkStatus::Queued);
        assert!(stopped.examples.is_empty());
        // What was written is kept on the branch, with the record.
        assert!(stopped.sent);
        assert_eq!(f.engine.snapshot().unwrap().work.failed, 1);
        // The network was not allowed, so no session had it.
        assert!(f.seen.lock().unwrap().iter().all(|r| !r.network));
        // A failed stage cannot be merged.
        assert!(f.engine.build_merge().is_err());

        // The customer takes it up again; this time the package can pass.
        let mut b = f.engine.build().unwrap().unwrap();
        b.packages[0].title = "Store".into();
        f.engine.store.save(BUILD, &Some(b)).unwrap();
        let again = f.engine.build_approve(false).unwrap();
        assert_eq!(again.phase, Phase::Building);
        assert_eq!(again.packages[0].status, WorkStatus::Queued);
        assert_eq!(again.packages[0].attempts, 0);
        let built = f.engine.build_run().unwrap();
        assert_eq!(built.phase, Phase::Done, "{:?}", built.problem);
        assert!(
            built
                .packages
                .iter()
                .all(|p| p.status == WorkStatus::Merged)
        );
    }

    #[test]
    fn a_renamed_feature_keeps_its_feature_owner() {
        let mut f = fixture(None);
        complete_setup(&f);
        let _remote = with_repository(&mut f);
        f.engine.chat_send("I want a to-do list").unwrap();
        f.engine.plan_draft(None).unwrap();
        for part in Part::ALL {
            f.engine.plan_approve(part).unwrap();
        }
        let seat = f.engine.snapshot().unwrap().seats[2].clone();
        assert_eq!(seat.scope, "F-001 Add a task");

        // The next version renames the feature. Its id stays.
        let mut plan = f.engine.plan().unwrap().unwrap();
        plan.version = 2;
        plan.features[0].name = "Save a task".into();
        plan.approved.clear();
        plan.saved = None;
        f.engine.store.save(PLAN, &Some(plan)).unwrap();
        for part in Part::ALL {
            f.engine.plan_approve(part).unwrap();
        }
        let seats = f.engine.snapshot().unwrap().seats;
        assert_eq!(seats.len(), 3, "no second feature owner for F-001");
        assert_eq!(seats[2].id, seat.id);
        assert_eq!(seats[2].scope, "F-001 Save a task");
    }

    #[test]
    fn a_plan_that_cannot_be_saved_stays_approved_and_can_be_saved_later() {
        let mut f = fixture(None);
        complete_setup(&f);
        f.engine.chat_send("I want a to-do list").unwrap();
        f.engine.plan_draft(None).unwrap();
        // The workspace has a file in it and is not a copy of any repository.
        std::fs::write(f.workspace.path().join("stray.txt"), "x").unwrap();
        f.engine.git_remote = Some("/nowhere".into());
        for part in Part::ALL {
            f.engine.plan_approve(part).unwrap();
        }
        let plan = f.engine.plan().unwrap().unwrap();
        assert!(plan.fully_approved());
        let saved = plan.saved.unwrap();
        assert!(saved.commit.is_empty());
        assert!(
            saved
                .problem
                .unwrap()
                .contains("not a copy of the repository")
        );
        assert_eq!(
            f.engine.snapshot().unwrap().seats.len(),
            1,
            "no one is recruited yet"
        );

        std::fs::remove_file(f.workspace.path().join("stray.txt")).unwrap();
        let remote = with_repository(&mut f);
        let plan = f.engine.plan_save().unwrap();
        assert!(plan.saved.unwrap().on_github);
        assert!(!files_in(&remote).is_empty());
        assert_eq!(f.engine.snapshot().unwrap().seats.len(), 3);
    }

    #[test]
    fn records_can_be_kept_on_this_pc() {
        let mut f = fixture(None);
        complete_setup(&f);
        let remote = with_repository(&mut f);
        f.engine.keep_records_local = true;
        f.engine.chat_send("I want a to-do list").unwrap();
        f.engine.plan_draft(None).unwrap();
        for part in Part::ALL {
            f.engine.plan_approve(part).unwrap();
        }
        let saved = f.engine.plan().unwrap().unwrap().saved.unwrap();
        assert!(!saved.commit.is_empty());
        assert!(!saved.on_github);
        assert!(saved.problem.unwrap().contains("on this PC"));
        assert!(files_in(&remote).is_empty(), "nothing was sent");
    }

    #[test]
    fn a_seat_is_shown_as_working_and_does_one_thing_at_a_time() {
        let f = fixture(None);
        complete_setup(&f);
        let owner = f.engine.snapshot().unwrap().seats[0].id.clone();
        assert_eq!(f.engine.snapshot().unwrap().seats[0].working_on, None);

        let working = f
            .engine
            .begin_work(&owner, Role::ProductOwner, "Drafting the plan")
            .unwrap();
        assert_eq!(
            f.engine.snapshot().unwrap().seats[0].working_on.as_deref(),
            Some("Drafting the plan")
        );
        let refused = f.engine.chat_send("hello").unwrap_err().to_string();
        assert!(
            refused.contains("the product owner is busy (drafting the plan)"),
            "{refused}"
        );
        assert!(f.seen.lock().unwrap().is_empty(), "no session was started");

        drop(working);
        f.engine.chat_send("hello").unwrap();
        assert_eq!(f.engine.snapshot().unwrap().seats[0].working_on, None);
    }

    #[test]
    fn a_seat_is_free_again_after_a_failed_session() {
        let f = fixture(Some("limit reached"));
        complete_setup(&f);
        assert!(f.engine.chat_send("hello").is_err());
        assert_eq!(f.engine.snapshot().unwrap().seats[0].working_on, None);
        let again = f.engine.chat_send("hello").unwrap_err().to_string();
        assert!(again.contains("limit reached"), "{again}");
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
