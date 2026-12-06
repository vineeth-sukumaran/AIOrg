//! The engine's part in building a stage: it recruits the team, runs each
//! seat's session, commits the work and keeps the customer's two decisions
//! (to start, and to merge) with the customer. See `crate::build`.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::*;
use crate::build::{self, Build, Member, Phase};
use crate::lifecycle::Process;
use crate::work::WorkStatus;

const ARCHITECT_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const DEVELOPER_TIMEOUT: Duration = Duration::from_secs(45 * 60);
const VERIFIER_TIMEOUT: Duration = Duration::from_secs(25 * 60);
const TESTER_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// How many file names the architect is shown.
const FILES_SHOWN: usize = 80;

/// A stage that was merged into the baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Built {
    pub stage: usize,
    pub plan_version: u32,
    pub merge: String,
    pub at: u64,
}

/// What the customer is offered before a stage is planned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildOptions {
    /// The next stage to build, counted from 1. `None` when there is none.
    pub stage: Option<usize>,
    /// The stage's features, as "F-001 Name".
    pub features: Vec<String>,
    /// A team the customer can take as it is or change.
    pub team: Vec<Member>,
    /// The chosen, signed-in tools that can write held to the work folder.
    pub writers: Vec<ToolId>,
    /// Why a stage cannot be built now, when it cannot.
    pub problem: Option<String>,
    pub built: Vec<Built>,
}

/// Resets the flag that says a stage is being built, also when it fails.
struct Running<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Engine {
    /// The stage being built or last built, if any.
    pub fn build(&self) -> Result<Option<Build>> {
        self.store.load(BUILD)
    }

    fn save_build(&self, build: &Build) -> Result<()> {
        let _guard = self.lock();
        self.store.save(BUILD, &Some(build.clone()))
    }

    fn noted(&self, seat: Option<&str>, text: String) -> Result<()> {
        let _guard = self.lock();
        self.note(seat, text)
    }

    /// The approved plan, the workspace and the repository address a build
    /// works with, or why there is none.
    fn build_ground(&self) -> Result<(Plan, PathBuf, String)> {
        let plan: Plan = self.store.load::<Option<Plan>>(PLAN)?.ok_or_else(|| {
            EngineError::Rule("there is no plan yet. Draft one with the product owner first".into())
        })?;
        let saved = plan.saved.as_ref().is_some_and(|s| !s.commit.is_empty());
        if !plan.fully_approved() || !saved {
            return Err(EngineError::Rule(
                "the plan has to be approved and saved before it is built".into(),
            ));
        }
        let mut state: SetupState = self.store.load(SETUP)?;
        state.normalise();
        let workspace = state
            .workspace
            .as_deref()
            .map(PathBuf::from)
            .ok_or_else(|| EngineError::Rule("the workspace folder is not set".into()))?;
        let repository = self
            .git_remote
            .clone()
            .or(state.repository.clone())
            .ok_or_else(|| EngineError::Rule("the repository is not set".into()))?;
        Ok((plan, workspace, repository))
    }

    /// The next stage to build and a team for it.
    pub fn build_options(&self) -> Result<BuildOptions> {
        let built: Vec<Built> = self.store.load(BUILT)?;
        let mut options = BuildOptions {
            stage: None,
            features: Vec::new(),
            team: Vec::new(),
            writers: Vec::new(),
            problem: None,
            built: built.clone(),
        };
        let plan = match self.build_ground() {
            Ok((plan, _, _)) => plan,
            Err(EngineError::Rule(why)) => {
                options.problem = Some(why);
                return Ok(options);
            }
            Err(e) => return Err(e),
        };
        let done = |stage: usize| {
            built
                .iter()
                .any(|b| b.stage == stage && b.plan_version == plan.version)
        };
        let Some(stage) = (1..=plan.rollout.len()).find(|s| !done(*s)) else {
            options.problem = Some("every stage of this plan has been built and merged".into());
            return Ok(options);
        };
        options.stage = Some(stage);
        options.features = plan.rollout[stage - 1]
            .features
            .iter()
            .filter_map(|id| plan.feature(id))
            .map(|f| format!("{} {}", f.id, f.name))
            .collect();

        let mut state: SetupState = self.store.load(SETUP)?;
        state.normalise();
        let reported: Vec<Discovery> = self.store.load(DISCOVERY)?;
        let signed_out = |tool: ToolId| {
            reported
                .iter()
                .any(|d| d.tool == tool && d.signed_in == Some(false))
        };
        options.writers = state
            .enabled_plans()
            .map(|p| p.tool)
            .filter(|t| tools::can_write(*t) && !signed_out(*t))
            .collect();
        let Some(owner) = state.product_owner.clone() else {
            options.problem = Some("no product owner is chosen".into());
            return Ok(options);
        };
        let Some(&writer) = options.writers.first() else {
            options.problem = Some(
                "writing code needs Codex or Antigravity, chosen and signed in: they are the tools OmniForge can hold to your work folder. Add one in setup".into(),
            );
            return Ok(options);
        };

        // A model that has passed the entrance test is taken before a
        // tool's own choice of model.
        let passed: Vec<TestResult> = self
            .entrance_results()?
            .into_iter()
            .filter(|r| r.passed)
            .collect();
        let tested = |tool: ToolId, not: Option<&Option<String>>| {
            passed
                .iter()
                .rev()
                .find(|r| r.tool == tool && not.is_none_or(|n| &r.model != n))
                .map(|r| r.model.clone())
        };
        let developer = Member {
            role: Role::Developer,
            tool: writer,
            model: tested(writer, None).unwrap_or(None),
        };
        // The checking seats are another tool where there is one, another
        // model where there is one, and otherwise the same in a session of
        // their own.
        let checker = match options.writers.iter().find(|t| **t != writer) {
            Some(&other) => (other, tested(other, None).unwrap_or(None)),
            None => (
                writer,
                tested(writer, Some(&developer.model)).unwrap_or(developer.model.clone()),
            ),
        };
        options.team = vec![
            Member {
                role: Role::SystemArchitect,
                tool: owner.tool,
                model: owner.model,
            },
            developer,
            Member {
                role: Role::Verifier,
                tool: checker.0,
                model: checker.1.clone(),
            },
            Member {
                role: Role::FeatureTester,
                tool: checker.0,
                model: checker.1,
            },
        ];
        Ok(options)
    }

    /// Splits a stage into work packages. Runs the system architect once;
    /// nothing is written. Members whose model has not taken the entrance
    /// test take it first.
    pub fn build_plan(&self, stage: usize, team: Vec<Member>) -> Result<Build> {
        if self.building.load(Ordering::SeqCst) {
            return Err(EngineError::Rule(
                "a stage is being built. Stop it or wait until it is done".into(),
            ));
        }
        let (plan, workspace, repository) = self.build_ground()?;
        let features: Vec<&crate::plan::Feature> = plan
            .rollout
            .get(stage.wrapping_sub(1))
            .ok_or_else(|| EngineError::Rule(format!("the plan has no stage {stage}")))?
            .features
            .iter()
            .filter_map(|id| plan.feature(id))
            .collect();
        if features.is_empty() {
            return Err(EngineError::Rule(format!("stage {stage} has no features")));
        }
        let team: Vec<Member> = team
            .into_iter()
            .map(|mut m| {
                m.model = m
                    .model
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                m
            })
            .collect();
        build::check_team(&team)?;

        // Every model on the team has passed the entrance test, or takes it.
        let mut team = team;
        for i in 0..team.len() {
            let (tool, model) = (team[i].tool, team[i].model.clone());
            if self.passed_entrance_test(tool, model.as_deref())? {
                continue;
            }
            let result = self.entrance_test(tool, model.clone())?;
            if !result.passed {
                return Err(EngineError::Rule(format!(
                    "{} did not pass the entrance test, so it cannot be the {}{}",
                    match &model {
                        Some(m) => format!("{}, {m}", tool.name()),
                        None => format!("{} with its own choice of model", tool.name()),
                    },
                    team[i].role.title().to_lowercase(),
                    result.problem.map(|p| format!(": {p}")).unwrap_or_default()
                )));
            }
            // The test may have found the name the tool accepts.
            for member in team
                .iter_mut()
                .filter(|m| m.tool == tool && m.model == model)
            {
                member.model = result.model.clone();
            }
        }

        repo::prepare_workspace(&workspace, &repository)?;
        let seats = self.build_seats(&features, &team, &[])?;
        let architect = team
            .iter()
            .find(|m| m.role == Role::SystemArchitect)
            .expect("checked");
        let answer = self.seat_session(
            &seats.architect,
            architect,
            &format!("Splitting stage {stage} into work packages"),
            build::architect_request(&plan, stage, &features, &file_names(&workspace)),
            &workspace,
            false,
            false,
            ARCHITECT_TIMEOUT,
        )?;
        let design = build::read_design(&answer, stage, &features)?;

        // The stage keeps the baseline it was first made from, also when
        // the workspace still stands on the stage's branch.
        let branch = build::branch_name(stage);
        let here = repo::current_branch(&workspace)?;
        let earlier: Option<Build> = self.store.load(BUILD)?;
        let baseline = match earlier {
            Some(b) if here == branch && b.branch == branch => b.baseline,
            _ if here == branch => "main".to_string(),
            _ => here,
        };
        let new = Build {
            stage,
            plan_version: plan.version,
            features: features.iter().map(|f| f.id.clone()).collect(),
            phase: Phase::Planned,
            team,
            design: design.design,
            test_command: design.test_command,
            access: design.access,
            network_allowed: None,
            packages: design.packages,
            examples: Vec::new(),
            branch,
            baseline,
            sent: false,
            merged: None,
            problem: None,
            started_at: crate::ids::now(),
            finished_at: None,
        };
        self.save_build(&new)?;
        self.noted(
            Some(&seats.architect),
            format!(
                "Stage {stage} was split into {} work packages",
                new.packages.len()
            ),
        )?;
        Ok(new)
    }

    /// The customer's one approval for a stage: the packages as planned,
    /// and whether commands may use the network. After this the stage runs
    /// without asking again (`build_run`). Also takes up a stage that
    /// failed or was stopped.
    pub fn build_approve(&self, network: bool) -> Result<Build> {
        if self.building.load(Ordering::SeqCst) {
            return Err(EngineError::Rule("the stage is already being built".into()));
        }
        let (plan, workspace, repository) = self.build_ground()?;
        let mut current: Build = self
            .build()?
            .ok_or_else(|| EngineError::NotFound("a planned stage".into()))?;
        if current.phase == Phase::Done || current.merged.is_some() {
            return Err(EngineError::Rule(
                "this stage has been built. Plan it again to build it again".into(),
            ));
        }
        repo::prepare_workspace(&workspace, &repository)?;
        if repo::has_changes(&workspace)? {
            return Err(EngineError::Rule(
                "the work folder holds changes that were not committed. Commit or remove them first, so that the stage starts from a known state".into(),
            ));
        }
        let features: Vec<&crate::plan::Feature> = current
            .features
            .iter()
            .filter_map(|id| plan.feature(id))
            .collect();
        let components: Vec<String> = current
            .packages
            .iter()
            .map(|p| p.component.clone())
            .collect();
        self.build_seats(&features, &current.team, &components)?;

        let _guard = self.lock();
        let mut backlog: Backlog = self.store.load(BACKLOG)?;
        for package in &mut current.packages {
            if package.work.is_empty() {
                package.work = backlog
                    .add_work_package(
                        &format!("{} {}", package.id, package.title),
                        &package.component,
                        Process::Construction,
                        None,
                        package.features.clone(),
                    )
                    .id
                    .clone();
            } else if package.status == WorkStatus::Failed {
                // Taken up again at the customer's word.
                backlog.move_work_package(&package.work, WorkStatus::Queued)?;
                package.status = WorkStatus::Queued;
            }
            if package.status != WorkStatus::Merged {
                package.attempts = 0;
            }
        }
        self.store.save(BACKLOG, &backlog)?;
        current.network_allowed = Some(network);
        current.phase = Phase::Building;
        current.problem = None;
        current.finished_at = None;
        self.store.save(BUILD, &Some(current.clone()))?;
        self.note(
            None,
            format!(
                "You approved stage {}: {} work packages, network for commands {}",
                current.stage,
                current.packages.len(),
                if network { "allowed" } else { "not allowed" }
            ),
        )?;
        Ok(current)
    }

    /// Asks a running build to stop. It stops after the session that is
    /// running; nothing that was written is thrown away.
    pub fn build_stop(&self) {
        self.stop_build.store(true, Ordering::SeqCst);
    }

    /// Builds the approved stage to its end. Blocks until then, so it is
    /// called from a thread of its own. What goes wrong is written into the
    /// build for the customer to see.
    pub fn build_run(&self) -> Result<Build> {
        if self.building.swap(true, Ordering::SeqCst) {
            return Err(EngineError::Rule("the stage is already being built".into()));
        }
        let _running = Running(&self.building);
        self.stop_build.store(false, Ordering::SeqCst);
        match self.build_steps() {
            Ok(build) => Ok(build),
            Err(e) => {
                let mut build: Build = self
                    .build()?
                    .ok_or_else(|| EngineError::NotFound("a stage to build".into()))?;
                build.phase = Phase::Failed;
                build.problem = Some(match &e {
                    EngineError::Rule(why) => why.clone(),
                    other => other.to_string(),
                });
                build.finished_at = Some(crate::ids::now());
                self.save_build(&build)?;
                self.noted(
                    None,
                    format!(
                        "Stage {} stopped: {}",
                        build.stage,
                        build.problem.clone().unwrap_or_default()
                    ),
                )?;
                Ok(build)
            }
        }
    }

    fn build_steps(&self) -> Result<Build> {
        let (plan, workspace, _) = self.build_ground()?;
        let mut b: Build = self
            .build()?
            .ok_or_else(|| EngineError::NotFound("a stage to build".into()))?;
        if !b.active() {
            return Err(EngineError::Rule(
                "the stage has to be approved before it is built".into(),
            ));
        }
        let network = b.network_allowed == Some(true);
        let features: Vec<&crate::plan::Feature> = b
            .features
            .iter()
            .filter_map(|id| plan.feature(id))
            .collect();
        let components: Vec<String> = b.packages.iter().map(|p| p.component.clone()).collect();
        let seats = self.build_seats(&features, &b.team, &components)?;
        let developer = b.member(Role::Developer).expect("checked").clone();
        let verifier = b.member(Role::Verifier).expect("checked").clone();
        let tester = b.member(Role::FeatureTester).expect("checked").clone();

        repo::start_branch(&workspace, &b.branch)?;

        for i in 0..b.packages.len() {
            while b.packages[i].status != WorkStatus::Merged {
                if self.stop_build.load(Ordering::SeqCst) {
                    return self.build_end(
                        b,
                        Phase::Stopped,
                        Some("You stopped it.".into()),
                        &workspace,
                    );
                }
                let component = b.packages[i].component.clone();
                let id = b.packages[i].id.clone();

                // ---- the developer writes the package
                self.move_package(&mut b, i, WorkStatus::Running)?;
                if b.packages[i].base.is_empty() {
                    b.packages[i].base = repo::head(&workspace)?;
                }
                self.save_build(&b)?;
                let findings = b.packages[i].findings.clone();
                let answer = self.seat_session(
                    &seats.developers[&component],
                    &developer,
                    &format!("Writing {id}"),
                    build::developer_request(&b, &b.packages[i], &plan, &findings),
                    &workspace,
                    true,
                    network,
                    DEVELOPER_TIMEOUT,
                )?;
                b.packages[i].report = build::read_developer(&answer);
                let commit = repo::commit_all(
                    &workspace,
                    &format!("Stage {}, {}: {}", b.stage, id, b.packages[i].title),
                )?;
                if commit.is_none() && b.packages[i].commit.is_none() {
                    // Nothing to verify: the developer changed no file.
                    b.packages[i].findings = vec!["No file was changed.".to_string()];
                    self.move_package(&mut b, i, WorkStatus::Failed)?;
                    if b.packages[i].attempts < build::MOST_ATTEMPTS {
                        self.move_package(&mut b, i, WorkStatus::Queued)?;
                        self.save_build(&b)?;
                        continue;
                    }
                    let why = format!(
                        "{id} was not written: the developer changed no file in {} tries.",
                        build::MOST_ATTEMPTS
                    );
                    return self.build_end(b, Phase::Failed, Some(why), &workspace);
                }
                if commit.is_some() {
                    b.packages[i].commit = commit;
                }

                // ---- the verifier checks it, in a session of its own
                self.move_package(&mut b, i, WorkStatus::Verifying)?;
                self.save_build(&b)?;
                let changed = repo::files_changed_since(&workspace, &b.packages[i].base)?;
                let answer = self.seat_session(
                    &seats.verifiers[&component],
                    &verifier,
                    &format!("Verifying {id}"),
                    build::verifier_request(&b, &b.packages[i], &changed),
                    &workspace,
                    true,
                    network,
                    VERIFIER_TIMEOUT,
                )?;
                if repo::discard_uncommitted(&workspace)? {
                    self.noted(
                        Some(&seats.verifiers[&component]),
                        format!("The verifier left changes behind while checking {id}. They were thrown away"),
                    )?;
                }
                let (passed, findings) = build::read_verdict(&answer);
                b.packages[i].findings = findings;
                if passed {
                    self.move_package(&mut b, i, WorkStatus::Merged)?;
                    self.save_build(&b)?;
                    self.noted(
                        Some(&seats.verifiers[&component]),
                        format!("{id} passed verification"),
                    )?;
                } else if b.packages[i].attempts < build::MOST_ATTEMPTS {
                    self.move_package(&mut b, i, WorkStatus::Queued)?;
                    self.save_build(&b)?;
                    self.noted(
                        Some(&seats.verifiers[&component]),
                        format!("{id} was sent back to the developer"),
                    )?;
                } else {
                    self.move_package(&mut b, i, WorkStatus::Failed)?;
                    let why = format!(
                        "{id} did not pass verification in {} tries. The verifier's findings are with the package.",
                        build::MOST_ATTEMPTS
                    );
                    return self.build_end(b, Phase::Failed, Some(why), &workspace);
                }
            }
        }

        // ---- the feature tester checks the customer's examples
        if self.stop_build.load(Ordering::SeqCst) {
            return self.build_end(
                b,
                Phase::Stopped,
                Some("You stopped it.".into()),
                &workspace,
            );
        }
        b.phase = Phase::Testing;
        self.save_build(&b)?;
        let answer = self.seat_session(
            &seats.tester,
            &tester,
            &format!("Checking the acceptance examples of stage {}", b.stage),
            build::tester_request(&b, &plan),
            &workspace,
            true,
            network,
            TESTER_TIMEOUT,
        )?;
        if repo::discard_uncommitted(&workspace)? {
            self.noted(
                Some(&seats.tester),
                "The feature tester left changes behind. They were thrown away".to_string(),
            )?;
        }
        b.examples = build::read_examples(&answer, &features);
        self.build_end(b, Phase::Done, None, &workspace)
    }

    /// Ends a build: writes its record on the stage's branch, sends the
    /// branch to the repository and saves how it went.
    fn build_end(
        &self,
        mut b: Build,
        phase: Phase,
        problem: Option<String>,
        workspace: &Path,
    ) -> Result<Build> {
        b.phase = phase;
        b.problem = problem;
        b.finished_at = Some(crate::ids::now());
        let record = format!("product/build/stage-{}.md", b.stage);
        let sent = repo::commit_files(
            workspace,
            &[(record, b.record())],
            &format!("Record of stage {}", b.stage),
        )
        .and_then(|_| {
            if self.keep_records_local {
                return Err(EngineError::Rule(
                    "this run keeps its work on this PC".into(),
                ));
            }
            repo::push_branch(workspace, &b.branch)
        });
        b.sent = sent.is_ok();
        if let Err(e) = sent
            && b.problem.is_none()
            && !self.keep_records_local
        {
            b.problem = Some(format!(
                "The work is on this PC, on the branch {}. {e}",
                b.branch
            ));
        }
        self.save_build(&b)?;
        let met = b.examples.iter().filter(|e| e.met == Some(true)).count();
        self.noted(
            None,
            match phase {
                Phase::Done => format!(
                    "Stage {} was built: {met} of {} acceptance examples met",
                    b.stage,
                    b.examples.len()
                ),
                Phase::Stopped => format!("Stage {} was stopped", b.stage),
                _ => format!(
                    "Stage {} could not be finished: {}",
                    b.stage,
                    b.problem.clone().unwrap_or_default()
                ),
            },
        )?;
        Ok(b)
    }

    /// The customer's second decision: bring the stage into the baseline.
    pub fn build_merge(&self) -> Result<Build> {
        if self.building.load(Ordering::SeqCst) {
            return Err(EngineError::Rule("the stage is still being built".into()));
        }
        let (_, workspace, _) = self.build_ground()?;
        let mut b: Build = self
            .build()?
            .ok_or_else(|| EngineError::NotFound("a built stage".into()))?;
        if b.phase != Phase::Done {
            return Err(EngineError::Rule(
                "only a stage that was built to its end can be merged".into(),
            ));
        }
        if b.merged.is_some() {
            return Err(EngineError::Rule("this stage is merged already".into()));
        }
        if repo::has_changes(&workspace)? {
            return Err(EngineError::Rule(
                "the work folder holds changes that were not committed. Commit or remove them first".into(),
            ));
        }
        let merge = repo::merge_into(
            &workspace,
            &b.baseline,
            &b.branch,
            &format!("Stage {} approved by the customer", b.stage),
        )?;
        let sent = if self.keep_records_local {
            Ok(())
        } else {
            repo::push(&workspace)
        };
        b.merged = Some(merge.clone());
        if let Err(e) = sent {
            b.problem = Some(format!(
                "Merged on this PC, but not sent to the repository. {e}"
            ));
        }
        let _guard = self.lock();
        let mut built: Vec<Built> = self.store.load(BUILT)?;
        built.push(Built {
            stage: b.stage,
            plan_version: b.plan_version,
            merge,
            at: crate::ids::now(),
        });
        self.store.save(BUILT, &built)?;
        self.store.save(BUILD, &Some(b.clone()))?;
        self.note(
            None,
            format!("You merged stage {} into {}", b.stage, b.baseline),
        )?;
        Ok(b)
    }

    /// Moves a package to a new status in the build and in the backlog,
    /// where the allowed moves are enforced.
    fn move_package(&self, b: &mut Build, i: usize, to: WorkStatus) -> Result<()> {
        let _guard = self.lock();
        let mut backlog: Backlog = self.store.load(BACKLOG)?;
        backlog.move_work_package(&b.packages[i].work, to)?;
        self.store.save(BACKLOG, &backlog)?;
        if to == WorkStatus::Running {
            b.packages[i].attempts += 1;
        }
        b.packages[i].status = to;
        Ok(())
    }

    /// Runs one session of a seat in the workspace and returns its answer.
    /// The seat shows as working while it runs, and what it used is counted.
    #[allow(clippy::too_many_arguments)]
    fn seat_session(
        &self,
        seat: &str,
        member: &Member,
        doing: &str,
        prompt: String,
        workspace: &Path,
        write_access: bool,
        network: bool,
        timeout: Duration,
    ) -> Result<String> {
        let (named, service, profile) = self.reach(member.tool, member.model.clone())?;
        let request = SessionRequest {
            prompt,
            role_card: rolecards::starter(member.role).map(str::to_string),
            workdir: workspace.to_path_buf(),
            model: named,
            write_access,
            network: write_access && network,
            service,
            profile,
            timeout,
        };
        let result = {
            let _working = self.begin_work(seat, member.role, doing)?;
            self.noted(Some(seat), doing.to_string())?;
            (self.connectors)(member.tool)?.run(&request)?
        };
        self.record_usage(member.tool, Some(seat), result.usage, result.cost_usd)?;
        Ok(result.text)
    }

    /// Finds or recruits the seats a stage needs, each by the seat the
    /// method says recruits it, and gives them the team's tools and models.
    fn build_seats(
        &self,
        features: &[&crate::plan::Feature],
        team: &[Member],
        components: &[String],
    ) -> Result<Seats> {
        let _guard = self.lock();
        let mut org: Org = self.store.load(ORG)?;
        let owner = org
            .product_owner()
            .map(|s| s.id.clone())
            .ok_or_else(|| EngineError::Rule("no product owner is appointed".into()))?;
        let of = |role: Role| {
            team.iter()
                .find(|m| m.role == role)
                .expect("checked")
                .clone()
        };
        let recruit =
            |org: &mut Org, by: &str, role: Role, scope: &str, member: &Member| -> Result<String> {
                let id = org.recruit(by, role, scope)?.id.clone();
                if let Some(seat) = org.seats.iter_mut().find(|s| s.id == id) {
                    seat.tool = Some(member.tool);
                    seat.model = member.model.clone();
                }
                Ok(id)
            };

        let architect_member = of(Role::SystemArchitect);
        let architect = recruit(
            &mut org,
            &owner,
            Role::SystemArchitect,
            "product",
            &architect_member,
        )?;
        // One software system in this version: the system architect's split
        // covers the software architect's level, and the software architect
        // is the seat that takes on the developers and verifiers.
        let software = recruit(
            &mut org,
            &architect,
            Role::SoftwareArchitect,
            "product",
            &architect_member,
        )?;

        let mut developers = HashMap::new();
        let mut verifiers = HashMap::new();
        for component in components {
            if developers.contains_key(component) {
                continue;
            }
            developers.insert(
                component.clone(),
                recruit(
                    &mut org,
                    &software,
                    Role::Developer,
                    component,
                    &of(Role::Developer),
                )?,
            );
            verifiers.insert(
                component.clone(),
                recruit(
                    &mut org,
                    &software,
                    Role::Verifier,
                    component,
                    &of(Role::Verifier),
                )?,
            );
        }

        // The feature tester is taken on by the owner of the stage's first
        // feature and checks the whole stage.
        let first = features.first().expect("a stage has features");
        let scope = format!("{} {}", first.id, first.name);
        let feature_owner = org.recruit(&owner, Role::FeatureOwner, &scope)?.id.clone();
        let stage_scope = features
            .iter()
            .map(|f| f.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let tester = recruit(
            &mut org,
            &feature_owner,
            Role::FeatureTester,
            &stage_scope,
            &of(Role::FeatureTester),
        )?;
        self.store.save(ORG, &org)?;
        Ok(Seats {
            architect,
            developers,
            verifiers,
            tester,
        })
    }
}

/// The seats of a stage, by their ids.
struct Seats {
    architect: String,
    /// By component.
    developers: HashMap<String, String>,
    verifiers: HashMap<String, String>,
    tester: String,
}

/// The names of the files in the work folder, two levels deep, without
/// Git's own folder and the plan's records.
fn file_names(workspace: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let skip = |name: &str| matches!(name, ".git" | "product" | "node_modules" | "target");
    let Ok(top) = std::fs::read_dir(workspace) else {
        return names;
    };
    let mut top: Vec<_> = top.flatten().collect();
    top.sort_by_key(|e| e.file_name());
    for entry in top {
        let name = entry.file_name().to_string_lossy().to_string();
        if skip(&name) {
            continue;
        }
        if entry.path().is_dir() {
            let mut inner: Vec<_> = std::fs::read_dir(entry.path())
                .map(|d| d.flatten().collect())
                .unwrap_or_default();
            inner.sort_by_key(|e: &std::fs::DirEntry| e.file_name());
            for e in inner {
                names.push(format!("{name}/{}", e.file_name().to_string_lossy()));
            }
        } else {
            names.push(name);
        }
        if names.len() >= FILES_SHOWN {
            names.truncate(FILES_SHOWN);
            break;
        }
    }
    names
}
