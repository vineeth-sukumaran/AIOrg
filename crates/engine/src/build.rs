//! Building one stage of the approved plan.
//!
//! The work goes down and up the V:
//!
//! 1. The system architect reads the stage's features and splits them into
//!    work packages, one component each, and names what the work needs from
//!    the PC (the network, commands). Nothing is written yet.
//! 2. The customer sees the packages and the access the work needs, and
//!    approves once. From there the stage runs without asking again.
//! 3. A developer writes each package and its tests in the workspace, on
//!    the stage's own branch. The engine commits the work.
//! 4. The verifier, another seat in a session of its own, checks each
//!    package. A package that fails goes back to the developer once.
//! 5. The feature tester checks the customer's acceptance examples against
//!    what was built.
//! 6. The branch goes to the repository with a record of all of it. The
//!    baseline changes only when the customer merges.
//!
//! This module holds the data, what each seat is asked, and how its answer
//! is read. Running the sessions is the engine's part.

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::plan::{Feature, Plan};
use crate::seat::Role;
use crate::tools::{self, ToolId};
use crate::work::WorkStatus;

/// How often a package may be written: once, and once more after the
/// verifier sent it back.
pub const MOST_ATTEMPTS: u32 = 2;
/// A stage is split into at most this many packages.
pub const MOST_PACKAGES: usize = 8;

/// The roles that work on a stage, in the order they act.
pub const TEAM: [Role; 4] = [
    Role::SystemArchitect,
    Role::Developer,
    Role::Verifier,
    Role::FeatureTester,
];

/// One seat of the team: who does a role, through which tool and model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub role: Role,
    pub tool: ToolId,
    pub model: Option<String>,
}

/// What the work needs from the PC, as the architect named it. The customer
/// approves it once, before anything is written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// Whether commands need the network, for example to fetch packages.
    pub network: bool,
    /// Why the network is needed, in the architect's words.
    pub why: String,
    /// The programs the work will run, such as a compiler or a test runner.
    pub commands: Vec<String>,
}

/// One work package: a piece of one component, small enough for a session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Package {
    /// For example `S1-P2`: stage 1, package 2.
    pub id: String,
    pub title: String,
    pub component: String,
    /// The features it serves, by id.
    pub features: Vec<String>,
    /// What to build.
    pub build: String,
    /// What must be true for it to count as done.
    pub done_when: Vec<String>,
    pub status: WorkStatus,
    pub attempts: u32,
    /// The commit that holds the work.
    pub commit: Option<String>,
    /// The developer's own account of what was done.
    pub report: String,
    /// What the verifier found the last time it checked.
    pub findings: Vec<String>,
    /// The commit the workspace was at before this package was begun.
    #[serde(default)]
    pub base: String,
    /// The package's entry in the backlog, once the stage was approved.
    #[serde(default)]
    pub work: String,
}

/// The feature tester's verdict on one of the customer's examples.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleResult {
    /// The example's id in the plan, for example `F-001-A2`.
    pub id: String,
    pub text: String,
    /// `None` until it has been checked.
    pub met: Option<bool>,
    /// What the tester ran or read, and what it saw.
    pub evidence: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Split into packages; waiting for the customer's approval.
    Planned,
    /// Packages are being written and verified.
    Building,
    /// The acceptance examples are being checked.
    Testing,
    /// Everything ran. The examples say how it went.
    Done,
    /// It could not go on; `problem` says why.
    Failed,
    /// The customer stopped it.
    Stopped,
}

/// One stage of the plan being built.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Build {
    /// The stage's number in the plan, starting at 1.
    pub stage: usize,
    /// The plan version the stage was taken from.
    pub plan_version: u32,
    pub features: Vec<String>,
    pub phase: Phase,
    pub team: Vec<Member>,
    /// The architect's note on how the product is put together.
    pub design: String,
    /// The command that runs the automated tests.
    pub test_command: String,
    pub access: Access,
    /// What the customer allowed when they approved: whether commands may
    /// use the network. `None` until they approved.
    pub network_allowed: Option<bool>,
    pub packages: Vec<Package>,
    pub examples: Vec<ExampleResult>,
    /// The stage's branch, and the branch it was made from.
    pub branch: String,
    pub baseline: String,
    /// Whether the branch is in the repository.
    pub sent: bool,
    /// The merge into the baseline, once the customer asked for it.
    pub merged: Option<String>,
    pub problem: Option<String>,
    pub started_at: u64,
    pub finished_at: Option<u64>,
}

impl Build {
    pub fn member(&self, role: Role) -> Option<&Member> {
        self.team.iter().find(|m| m.role == role)
    }

    /// Whether the stage is running or waiting to run.
    pub fn active(&self) -> bool {
        matches!(self.phase, Phase::Building | Phase::Testing)
    }

    /// Whether every example of the stage was checked and met.
    pub fn all_examples_met(&self) -> bool {
        !self.examples.is_empty() && self.examples.iter().all(|e| e.met == Some(true))
    }

    /// The record of the stage that is kept in the repository.
    pub fn record(&self) -> String {
        let who = |role: Role| {
            self.member(role)
                .map(|m| match &m.model {
                    Some(model) => format!("{}, {model}", m.tool.name()),
                    None => format!("{}, its own choice of model", m.tool.name()),
                })
                .unwrap_or_else(|| "not named".to_string())
        };
        let mut text = format!(
            "# Stage {} of plan version {}\n\nFeatures: {}\n\nBranch: `{}`, made from `{}`.\n\n",
            self.stage,
            self.plan_version,
            self.features.join(", "),
            self.branch,
            self.baseline
        );
        text.push_str("## Who did what\n\n");
        for role in TEAM {
            text.push_str(&format!("- {}: {}\n", role.title(), who(role)));
        }
        text.push_str(&format!(
            "\n## Access approved by the customer\n\n- Network for commands: {}\n- Commands the work runs: {}\n",
            match self.network_allowed {
                Some(true) => "allowed",
                Some(false) => "not allowed",
                None => "not decided",
            },
            if self.access.commands.is_empty() {
                "none named".to_string()
            } else {
                self.access.commands.join(", ")
            }
        ));
        text.push_str(&format!(
            "\n## Design\n\n{}\n\nTests are run with: `{}`\n",
            self.design.trim(),
            self.test_command
        ));
        text.push_str("\n## Work packages\n");
        for p in &self.packages {
            text.push_str(&format!(
                "\n### {} {}\n\n- Component: {}\n- Features: {}\n- State: {}\n- Times written: {}\n- Commit: {}\n",
                p.id,
                p.title,
                p.component,
                p.features.join(", "),
                match p.status {
                    WorkStatus::Merged => "verified",
                    WorkStatus::Failed => "failed verification",
                    WorkStatus::Queued => "not started",
                    WorkStatus::Running => "being written",
                    WorkStatus::Verifying => "being verified",
                },
                p.attempts,
                p.commit.as_deref().unwrap_or("none")
            ));
            for done in &p.done_when {
                text.push_str(&format!("- Done when: {done}\n"));
            }
            if !p.report.trim().is_empty() {
                text.push_str(&format!("- Developer: {}\n", one_line(&p.report)));
            }
            for finding in &p.findings {
                text.push_str(&format!("- Verifier: {}\n", one_line(finding)));
            }
        }
        text.push_str("\n## Acceptance examples\n\n");
        if self.examples.is_empty() {
            text.push_str("Not checked.\n");
        }
        for e in &self.examples {
            text.push_str(&format!(
                "- {} {}: {}{}\n",
                e.id,
                match e.met {
                    Some(true) => "met",
                    Some(false) => "NOT met",
                    None => "not checked",
                },
                one_line(&e.text),
                if e.evidence.trim().is_empty() {
                    String::new()
                } else {
                    format!(" Evidence: {}", one_line(&e.evidence))
                }
            ));
        }
        text
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The branch a stage is built on.
pub fn branch_name(stage: usize) -> String {
    format!("stage-{stage}")
}

/// Checks a team against the method's rules: every role is filled once,
/// and the seats that write or run the product use a tool that is held to
/// the work folder.
pub fn check_team(team: &[Member]) -> Result<()> {
    for role in TEAM {
        match team.iter().filter(|m| m.role == role).count() {
            1 => {}
            0 => {
                return Err(EngineError::Rule(format!(
                    "the stage needs a {}",
                    role.title().to_lowercase()
                )));
            }
            _ => {
                return Err(EngineError::Rule(format!(
                    "the stage has one {} only",
                    role.title().to_lowercase()
                )));
            }
        }
    }
    for member in team {
        if member.role != Role::SystemArchitect && !tools::can_write(member.tool) {
            return Err(EngineError::Rule(format!(
                "the {} writes or runs the product, and {} has no way to do that which is held to the work folder. Choose Codex or Antigravity for it",
                member.role.title().to_lowercase(),
                member.tool.name()
            )));
        }
    }
    Ok(())
}

// ---- what each seat is asked ---------------------------------------------------

fn features_text(features: &[&Feature]) -> String {
    let mut text = String::new();
    for f in features {
        text.push_str(&format!(
            "\n{} {}\n{}\n",
            f.id,
            f.name,
            f.description.trim()
        ));
        for e in &f.examples {
            text.push_str(&format!("  - {}: {}\n", e.id, e.text.trim()));
        }
    }
    text
}

fn rules_text(plan: &Plan) -> String {
    if plan.rules.is_empty() {
        return "none".to_string();
    }
    plan.rules
        .iter()
        .map(|r| format!("- {}", r.trim()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the system architect is asked. `files` are the names in the
/// workspace now, so that it builds on what is there.
pub fn architect_request(
    plan: &Plan,
    stage: usize,
    features: &[&Feature],
    files: &[String],
) -> String {
    let others: Vec<String> = plan
        .features
        .iter()
        .filter(|f| !features.iter().any(|s| s.id == f.id))
        .map(|f| format!("{} {}", f.id, f.name))
        .collect();
    format!(
        "{ARCHITECT_REQUEST}\n\
         The product: {}\n\n\
         Rules the customer approved:\n{}\n\n\
         Stage {stage}. Its features and the customer's acceptance examples:\n{}\n\
         Later features, for context only: {}\n\n\
         Files in the work folder now: {}\n",
        plan.summary.trim(),
        rules_text(plan),
        features_text(features),
        if others.is_empty() {
            "none".to_string()
        } else {
            others.join("; ")
        },
        if files.is_empty() {
            "none, apart from the plan's records".to_string()
        } else {
            files.join(", ")
        }
    )
}

const ARCHITECT_REQUEST: &str = r#"Split one stage of an approved plan into work packages. Do not write code and do not change files.

Answer with one JSON object and nothing else:
{"design": "", "test_command": "", "needs_network": false, "network_why": "", "commands": [],
 "packages": [{"title": "", "component": "", "features": [], "build": "", "done_when": []}]}

- "design": in a few sentences, how the product is put together: the language and tools, the folders, how it is run. Choose what is simplest for this product and common enough to be maintained. Build on what is in the work folder.
- "test_command": the one command that runs all automated tests from the work folder.
- "needs_network": true only if commands must reach the network, for example to fetch packages. "network_why": what for.
- "commands": the programs the work will run, such as a compiler, a package manager or a test runner.
- "packages": at most 8, in the order they must be built. Each changes one component and is small enough to write and test in one sitting. "features" names the feature ids it serves. "build" says what to make. "done_when" lists what can be checked when it is finished, automated tests among them.
- Every acceptance example of the stage must be covered by some package. Plan only this stage.
"#;

/// What the developer is asked for one package. `findings` are the
/// verifier's, when the package comes back.
pub fn developer_request(
    build: &Build,
    package: &Package,
    plan: &Plan,
    findings: &[String],
) -> String {
    let features: Vec<&Feature> = plan
        .features
        .iter()
        .filter(|f| package.features.contains(&f.id))
        .collect();
    let mut text = format!(
        "{DEVELOPER_REQUEST}\n\
         Work package {}: {}\nComponent: {}\nWhat to build: {}\nDone when:\n{}\n\n\
         How the product is put together: {}\nThe tests are run with: {}\n\n\
         The features this serves, with the customer's acceptance examples:\n{}\n\
         Rules the customer approved:\n{}\n",
        package.id,
        package.title,
        package.component,
        package.build.trim(),
        package
            .done_when
            .iter()
            .map(|d| format!("- {}", d.trim()))
            .collect::<Vec<_>>()
            .join("\n"),
        build.design.trim(),
        build.test_command,
        features_text(&features),
        rules_text(plan),
    );
    if !findings.is_empty() {
        text.push_str(
            "\nThis package was written once and the verifier sent it back. Put right what it found:\n",
        );
        for f in findings {
            text.push_str(&format!("- {}\n", f.trim()));
        }
    }
    text
}

const DEVELOPER_REQUEST: &str = r#"Write one work package of a product, with its automated tests, in the folder you are in.

- Work only inside this folder. Do not touch the folder named product: it holds the customer's plan.
- Write the code and automated tests for what the package asks, and no more. Keep to how the product is put together.
- Run the tests before you finish and put right what fails.
- Do not commit and do not push; that is done for you.
- If something cannot be done, say so plainly instead of pretending.

When you have finished, end your answer with one JSON object:
{"summary": "", "tests_passed": true, "open": ""}
- "summary": what you made, in two or three sentences. "tests_passed": whether the tests ran and passed. "open": anything not done or not sure, or "".
"#;

/// What the verifier is asked for one package.
pub fn verifier_request(build: &Build, package: &Package, changed: &[String]) -> String {
    format!(
        "{VERIFIER_REQUEST}\n\
         Work package {}: {}\nComponent: {}\nWhat was to be built: {}\nDone when:\n{}\n\n\
         How the product is put together: {}\nThe tests are run with: {}\n\n\
         Files the developer changed: {}\nThe developer's own account: {}\n",
        package.id,
        package.title,
        package.component,
        package.build.trim(),
        package
            .done_when
            .iter()
            .map(|d| format!("- {}", d.trim()))
            .collect::<Vec<_>>()
            .join("\n"),
        build.design.trim(),
        build.test_command,
        if changed.is_empty() {
            "none".to_string()
        } else {
            changed.join(", ")
        },
        one_line(&package.report),
    )
}

const VERIFIER_REQUEST: &str = r#"Check one work package that another agent wrote. You did not write it, and its author's account is a claim to check, not a fact.

- Read the changed files. Run the tests yourself.
- Go through the "done when" list one by one. A point counts only if you saw it hold.
- Look for what the tests do not cover: wrong results, missing cases, anything outside the package.
- Do not change any file. Whatever you change is thrown away.

Answer with one JSON object and nothing else:
{"passed": false, "findings": []}
- "passed": true only if every "done when" point holds and the tests pass.
- "findings": each thing that is wrong or missing, one per entry, exact enough for the author to put right. Empty when it passed.
"#;

/// What the feature tester is asked once every package is verified.
pub fn tester_request(build: &Build, plan: &Plan) -> String {
    let features: Vec<&Feature> = plan
        .features
        .iter()
        .filter(|f| build.features.contains(&f.id))
        .collect();
    format!(
        "{TESTER_REQUEST}\n\
         How the product is put together: {}\nThe tests are run with: {}\n\n\
         The features of this stage and the customer's acceptance examples:\n{}",
        build.design.trim(),
        build.test_command,
        features_text(&features),
    )
}

const TESTER_REQUEST: &str = r#"Check a product against its customer's acceptance examples. The product is in the folder you are in. You did not build it.

- Take each example as the customer wrote it. Use the product the way the example says, where you can: run it, and compare what happens with what the example expects.
- An example counts as met only if you saw it hold. A passing test that does not do what the example says is not enough.
- Do not change any file. Whatever you change is thrown away.

Answer with one JSON object and nothing else:
{"examples": [{"id": "", "met": false, "evidence": ""}]}
- One entry for every example, by its id. "evidence": what you ran or read and what you saw, in one or two sentences.
"#;

// ---- reading the answers ---------------------------------------------------------

/// The last JSON object in an answer: seats are asked to end with one.
fn json_in(answer: &str) -> Option<serde_json::Value> {
    let bytes = answer.as_bytes();
    let mut end = answer.len();
    while let Some(close) = answer[..end].rfind('}') {
        let mut depth = 0usize;
        let mut in_text = false;
        let mut start = None;
        // Walk back to the brace that opens this object.
        let mut i = close + 1;
        while i > 0 {
            i -= 1;
            let c = bytes[i];
            if c == b'"' {
                // Count the backslashes before it: an odd count escapes it.
                let escaped = bytes[..i].iter().rev().take_while(|b| **b == b'\\').count() % 2 == 1;
                if !escaped {
                    in_text = !in_text;
                }
            } else if !in_text {
                if c == b'}' {
                    depth += 1;
                } else if c == b'{' {
                    depth -= 1;
                    if depth == 0 {
                        start = Some(i);
                        break;
                    }
                }
            }
        }
        if let Some(start) = start
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&answer[start..=close])
            && value.is_object()
        {
            return Some(value);
        }
        end = close;
    }
    None
}

fn text_of(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn list_of(value: &serde_json::Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// The architect's split of a stage.
#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    pub design: String,
    pub test_command: String,
    pub access: Access,
    pub packages: Vec<Package>,
}

/// Reads the architect's answer and holds it to the rules: there are
/// packages, each serves features of this stage, and every feature of the
/// stage is served.
pub fn read_design(answer: &str, stage: usize, features: &[&Feature]) -> Result<Design> {
    let bad = |why: &str| EngineError::BadOutput {
        tool: "The system architect".to_string(),
        message: why.to_string(),
    };
    let value = json_in(answer).ok_or_else(|| bad("its answer holds no plan for the stage"))?;
    let proposed = value
        .get("packages")
        .and_then(|p| p.as_array())
        .cloned()
        .unwrap_or_default();
    let in_stage = |id: &str| features.iter().any(|f| f.id.eq_ignore_ascii_case(id));

    let mut packages = Vec::new();
    for item in proposed.iter().take(MOST_PACKAGES) {
        let title = text_of(item, "title");
        let build = text_of(item, "build");
        if title.is_empty() || build.is_empty() {
            continue;
        }
        let mut serves: Vec<String> = list_of(item, "features")
            .into_iter()
            .filter(|id| in_stage(id))
            .map(|id| id.to_uppercase())
            .collect();
        if serves.is_empty() {
            // A package that names no feature of this stage serves them all.
            serves = features.iter().map(|f| f.id.clone()).collect();
        }
        let component = text_of(item, "component");
        packages.push(Package {
            id: format!("S{stage}-P{}", packages.len() + 1),
            title,
            component: if component.is_empty() {
                "product".to_string()
            } else {
                component
            },
            features: serves,
            build,
            done_when: list_of(item, "done_when"),
            status: WorkStatus::Queued,
            attempts: 0,
            commit: None,
            report: String::new(),
            findings: Vec::new(),
            base: String::new(),
            work: String::new(),
        });
    }
    if packages.is_empty() {
        return Err(bad("it named no work package"));
    }
    if let Some(missed) = features
        .iter()
        .find(|f| !packages.iter().any(|p| p.features.contains(&f.id)))
    {
        return Err(bad(&format!("no work package serves {}", missed.id)));
    }
    let test_command = text_of(&value, "test_command");
    if test_command.is_empty() {
        return Err(bad("it did not say how the tests are run"));
    }
    Ok(Design {
        design: text_of(&value, "design"),
        test_command,
        access: Access {
            network: value
                .get("needs_network")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            why: text_of(&value, "network_why"),
            commands: list_of(&value, "commands"),
        },
        packages,
    })
}

/// The developer's own account. An answer without the closing object is
/// kept as it is: the verifier judges the work, not the account.
pub fn read_developer(answer: &str) -> String {
    match json_in(answer) {
        Some(value) => {
            let summary = text_of(&value, "summary");
            let open = text_of(&value, "open");
            let tests = match value.get("tests_passed").and_then(|v| v.as_bool()) {
                Some(true) => " Tests passed, it says.",
                Some(false) => " Tests did not pass, it says.",
                None => "",
            };
            let open = if open.is_empty() {
                String::new()
            } else {
                format!(" Left open: {open}")
            };
            format!("{summary}{tests}{open}").trim().to_string()
        }
        None => answer.trim().chars().take(600).collect(),
    }
}

/// The verifier's verdict. An answer that cannot be read is not a pass.
pub fn read_verdict(answer: &str) -> (bool, Vec<String>) {
    let Some(value) = json_in(answer) else {
        return (
            false,
            vec!["The verifier's answer could not be read, so nothing counts as checked.".into()],
        );
    };
    let findings = list_of(&value, "findings");
    let passed = value.get("passed").and_then(|v| v.as_bool()) == Some(true);
    // Findings and a pass do not go together: the findings win.
    (passed && findings.is_empty(), findings)
}

/// The feature tester's verdicts, one for every example of the stage. An
/// example the tester did not answer for stays unchecked.
pub fn read_examples(answer: &str, features: &[&Feature]) -> Vec<ExampleResult> {
    let said: Vec<serde_json::Value> = json_in(answer)
        .and_then(|v| v.get("examples").and_then(|e| e.as_array()).cloned())
        .unwrap_or_default();
    features
        .iter()
        .flat_map(|f| f.examples.iter())
        .map(|example| {
            let found = said
                .iter()
                .find(|s| text_of(s, "id").eq_ignore_ascii_case(&example.id));
            ExampleResult {
                id: example.id.clone(),
                text: example.text.clone(),
                met: found.and_then(|s| s.get("met").and_then(|m| m.as_bool())),
                evidence: found.map(|s| text_of(s, "evidence")).unwrap_or_default(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Example;

    fn feature(id: &str, examples: &[&str]) -> Feature {
        Feature {
            id: id.to_string(),
            name: format!("Feature {id}"),
            description: "It does a thing.".into(),
            examples: examples
                .iter()
                .enumerate()
                .map(|(i, text)| Example {
                    id: format!("{id}-A{}", i + 1),
                    text: text.to_string(),
                })
                .collect(),
            last_example_number: examples.len() as u32,
        }
    }

    fn member(role: Role, tool: ToolId) -> Member {
        Member {
            role,
            tool,
            model: None,
        }
    }

    #[test]
    fn a_team_fills_every_role_and_writers_are_held_to_the_folder() {
        let mut team = vec![
            member(Role::SystemArchitect, ToolId::ClaudeCode),
            member(Role::Developer, ToolId::Codex),
            member(Role::Verifier, ToolId::Antigravity),
            member(Role::FeatureTester, ToolId::Antigravity),
        ];
        check_team(&team).unwrap();
        // The architect only reads, so any tool will do. The others must
        // be held to the work folder.
        team[1].tool = ToolId::ClaudeCode;
        let refused = check_team(&team).unwrap_err().to_string();
        assert!(
            refused.contains("the developer writes or runs the product"),
            "{refused}"
        );
        team[1].tool = ToolId::Codex;
        team.pop();
        assert!(
            check_team(&team)
                .unwrap_err()
                .to_string()
                .contains("feature tester")
        );
        team.push(member(Role::Verifier, ToolId::Codex));
        team.push(member(Role::FeatureTester, ToolId::Codex));
        assert!(
            check_team(&team)
                .unwrap_err()
                .to_string()
                .contains("one verifier only")
        );
    }

    #[test]
    fn the_architects_split_is_read_and_held_to_the_stage() {
        let f1 = feature("F-001", &["c2f 100 prints 212.0"]);
        let f2 = feature("F-002", &["f2c 212 prints 100.0"]);
        let answer = r#"Here is the split.
{"design": "A Python package with a command.", "test_command": "python -m pytest", "needs_network": true,
 "network_why": "pytest is fetched once", "commands": ["python", "pip", " "],
 "packages": [
   {"title": "Converter", "component": "core", "features": ["f-001", "F-009"], "build": "The two formulas.", "done_when": ["tests pass"]},
   {"title": "No build text", "features": ["F-002"]},
   {"title": "Command", "features": [], "build": "The command line."}
 ]}"#;
        let design = read_design(answer, 3, &[&f1, &f2]).unwrap();
        assert_eq!(design.test_command, "python -m pytest");
        assert!(design.access.network);
        assert_eq!(design.access.commands, ["python", "pip"]);
        assert_eq!(design.packages.len(), 2);
        assert_eq!(design.packages[0].id, "S3-P1");
        // A feature that is not of this stage is dropped.
        assert_eq!(design.packages[0].features, ["F-001"]);
        // A package that names none serves the whole stage.
        assert_eq!(design.packages[1].id, "S3-P2");
        assert_eq!(design.packages[1].features, ["F-001", "F-002"]);
        assert_eq!(design.packages[1].component, "product");

        // Every feature of the stage must be served.
        let only_one = r#"{"test_command": "t", "packages": [{"title": "A", "features": ["F-001"], "build": "b"}]}"#;
        let err = read_design(only_one, 1, &[&f1, &f2])
            .unwrap_err()
            .to_string();
        assert!(err.contains("no work package serves F-002"), "{err}");
        assert!(read_design("no json", 1, &[&f1]).is_err());
        let no_tests = r#"{"packages": [{"title": "A", "build": "b"}]}"#;
        assert!(
            read_design(no_tests, 1, &[&f1])
                .unwrap_err()
                .to_string()
                .contains("how the tests are run")
        );
    }

    #[test]
    fn a_verdict_passes_only_when_it_says_so_and_finds_nothing() {
        assert_eq!(
            read_verdict(r#"{"passed": true, "findings": []}"#),
            (true, vec![])
        );
        let (passed, findings) =
            read_verdict(r#"It looks fine. {"passed": true, "findings": ["No test for zero."]}"#);
        assert!(!passed);
        assert_eq!(findings, ["No test for zero."]);
        assert!(!read_verdict(r#"{"findings": []}"#).0);
        let (passed, findings) = read_verdict("All good!");
        assert!(!passed);
        assert!(findings[0].contains("could not be read"));
    }

    #[test]
    fn every_example_gets_a_verdict_or_stays_unchecked() {
        let f1 = feature("F-001", &["one", "two", "three"]);
        let answer = r#"{"examples": [
            {"id": "f-001-a1", "met": true, "evidence": "Ran it; saw 212.0."},
            {"id": "F-001-A2", "met": false, "evidence": "Printed 211."},
            {"id": "F-009-A1", "met": true, "evidence": "not ours"}]}"#;
        let results = read_examples(answer, &[&f1]);
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].met, Some(true));
        assert_eq!(results[1].met, Some(false));
        assert_eq!(results[1].evidence, "Printed 211.");
        assert_eq!(results[2].met, None);
        assert!(
            read_examples("nothing", &[&f1])
                .iter()
                .all(|e| e.met.is_none())
        );
    }

    #[test]
    fn the_last_object_in_an_answer_is_the_one_read() {
        let answer = r#"I wrote {"a": 1} first. Then: {"summary": "Made the \"core\" {x}.", "tests_passed": true, "open": ""}"#;
        assert_eq!(
            read_developer(answer),
            "Made the \"core\" {x}. Tests passed, it says."
        );
        assert_eq!(read_developer("Just prose."), "Just prose.");
    }
}
