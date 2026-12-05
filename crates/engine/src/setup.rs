//! What the customer decides during setup: which subscriptions to use,
//! where the product lives, which tool holds the product owner seat, and
//! how much of each subscription the organisation may use.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::github;
use crate::tools::ToolId;

/// One AI subscription, reached through its vendor's tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanSetup {
    pub tool: ToolId,
    pub enabled: bool,
    /// The plan as the customer names it, for example "Max 20x".
    pub plan_name: String,
    /// Prepaid credits the customer wants used, if any.
    pub credits: Option<u64>,
    /// The share of this subscription the organisation may use, 1 to 100.
    /// The rest is reserved for the customer's own work.
    pub share_percent: u8,
    /// The customer asked to use this subscription more than the others.
    pub preferred: bool,
}

impl PlanSetup {
    pub fn new(tool: ToolId) -> PlanSetup {
        PlanSetup {
            tool,
            enabled: false,
            plan_name: String::new(),
            credits: None,
            share_percent: 50,
            preferred: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductOwnerChoice {
    pub tool: ToolId,
    /// The model name as the tool expects it. `None` uses the tool's default.
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupState {
    pub plans: Vec<PlanSetup>,
    /// The GitHub repository that holds the product's baseline.
    pub repository: Option<String>,
    /// The one folder on this PC where agents may work.
    pub workspace: Option<String>,
    pub product_owner: Option<ProductOwnerChoice>,
    /// Set when the customer finished setup with no open problems.
    pub completed: bool,
}

impl Default for SetupState {
    fn default() -> Self {
        SetupState {
            plans: ToolId::ALL.into_iter().map(PlanSetup::new).collect(),
            repository: None,
            workspace: None,
            product_owner: None,
            completed: false,
        }
    }
}

impl SetupState {
    pub fn plan(&self, tool: ToolId) -> Option<&PlanSetup> {
        self.plans.iter().find(|p| p.tool == tool)
    }

    pub fn enabled_plans(&self) -> impl Iterator<Item = &PlanSetup> {
        self.plans.iter().filter(|p| p.enabled)
    }

    /// Makes sure every known tool has an entry, so settings saved by an
    /// older version keep working when a tool is added.
    pub fn normalise(&mut self) {
        for tool in ToolId::ALL {
            if self.plan(tool).is_none() {
                self.plans.push(PlanSetup::new(tool));
            }
        }
    }

    /// Everything that still stops setup from finishing, in plain words.
    /// An empty list means setup is ready.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();

        let enabled: Vec<&PlanSetup> = self.enabled_plans().collect();
        if enabled.is_empty() {
            problems.push("Choose at least one AI subscription.".to_string());
        }
        if !enabled.iter().any(|p| p.tool.has_connector()) && !enabled.is_empty() {
            problems.push(
                "Choose at least one subscription this version can run: Claude Code or Codex."
                    .to_string(),
            );
        }
        for plan in &enabled {
            if !(1..=100).contains(&plan.share_percent) {
                problems.push(format!(
                    "Set the share for {} between 1 and 100 percent.",
                    plan.tool.name()
                ));
            }
        }

        match self.repository.as_deref().map(str::trim) {
            None | Some("") => problems.push("Enter the GitHub repository.".to_string()),
            Some(url) if github::parse_repository(url).is_none() => problems.push(
                "The repository address is not a GitHub address, such as https://github.com/owner/name."
                    .to_string(),
            ),
            Some(_) => {}
        }

        match self.workspace.as_deref().map(str::trim) {
            None | Some("") => problems.push("Choose the workspace folder.".to_string()),
            Some(dir) if !Path::new(dir).is_dir() => {
                problems.push("The workspace folder does not exist.".to_string())
            }
            Some(_) => {}
        }

        match &self.product_owner {
            None => problems.push("Choose the tool for the product owner.".to_string()),
            Some(choice) => {
                if !choice.tool.has_connector() {
                    problems.push(format!(
                        "{} cannot hold the product owner seat in this version.",
                        choice.tool.name()
                    ));
                } else if !self.plan(choice.tool).is_some_and(|p| p.enabled) {
                    problems.push(format!(
                        "The product owner uses {}, which is not among the chosen subscriptions.",
                        choice.tool.name()
                    ));
                }
            }
        }

        problems
    }

    pub fn is_ready(&self) -> bool {
        self.problems().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(workspace: &Path) -> SetupState {
        let mut s = SetupState::default();
        for p in &mut s.plans {
            if p.tool == ToolId::ClaudeCode {
                p.enabled = true;
                p.plan_name = "Max".into();
                p.share_percent = 60;
            }
        }
        s.repository = Some("https://github.com/owner/product".into());
        s.workspace = Some(workspace.display().to_string());
        s.product_owner = Some(ProductOwnerChoice {
            tool: ToolId::ClaudeCode,
            model: None,
        });
        s
    }

    #[test]
    fn a_fresh_setup_lists_every_missing_piece() {
        let problems = SetupState::default().problems();
        assert_eq!(problems.len(), 4, "{problems:?}");
    }

    #[test]
    fn a_complete_setup_has_no_problems() {
        let dir = tempfile::tempdir().unwrap();
        assert!(ready(dir.path()).is_ready());
    }

    #[test]
    fn the_product_owner_must_use_a_chosen_subscription() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ready(dir.path());
        s.product_owner = Some(ProductOwnerChoice {
            tool: ToolId::Codex,
            model: None,
        });
        let problems = s.problems();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("Codex"));
    }

    #[test]
    fn the_share_must_leave_a_valid_range() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ready(dir.path());
        s.plans[0].share_percent = 0;
        assert!(s.problems().iter().any(|p| p.contains("share")));
    }

    #[test]
    fn a_missing_workspace_folder_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ready(dir.path());
        s.workspace = Some(dir.path().join("gone").display().to_string());
        assert!(s.problems().iter().any(|p| p.contains("does not exist")));
    }

    #[test]
    fn a_tool_without_a_connector_cannot_be_the_only_subscription() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ready(dir.path());
        for p in &mut s.plans {
            p.enabled = p.tool == ToolId::GeminiCli;
        }
        assert!(
            s.problems()
                .iter()
                .any(|p| p.contains("this version can run"))
        );
    }

    #[test]
    fn normalise_adds_tools_missing_from_older_settings() {
        let mut s = SetupState::default();
        s.plans.retain(|p| p.tool != ToolId::Antigravity);
        s.normalise();
        assert!(s.plan(ToolId::Antigravity).is_some());
    }
}
