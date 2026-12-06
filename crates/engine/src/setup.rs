//! What the customer decides during setup: which subscriptions to use,
//! where the product lives, which tool holds the product owner seat, and
//! how much of each subscription the organisation may use.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::cost::{Billing, Price};
use crate::github;
use crate::tools::{ServiceAccess, ToolId};

/// One AI subscription, reached through its vendor's tool. The plan's
/// name, models and limits are not kept here: the tool reports them
/// (see `tools::discovery`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanSetup {
    pub tool: ToolId,
    pub enabled: bool,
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

/// A model service the customer added that has no tool of its own: one
/// billed per use, a gateway, or a model server on their PC. A tool the
/// customer already has reaches it for them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Service {
    /// Short name used in settings: lower-case letters, digits and `_`.
    pub id: String,
    /// The name the customer sees.
    pub name: String,
    /// The address of the service's API.
    pub base_url: String,
    /// The environment variable that holds the key. The app keeps this
    /// name, never the key.
    pub key_variable: Option<String>,
    /// The models to use, by the names the service gives them.
    pub models: Vec<String>,
    pub billing: Billing,
    /// What the service charges, when the customer entered it.
    pub price: Option<Price>,
}

/// Names Codex keeps for its own providers.
const RESERVED_SERVICE_IDS: [&str; 3] = ["openai", "ollama", "lmstudio"];

fn is_identifier(text: &str, lower_only: bool) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && (!lower_only || !text.chars().any(|c| c.is_ascii_uppercase()))
}

impl Service {
    pub fn access(&self) -> ServiceAccess {
        ServiceAccess {
            id: self.id.clone(),
            name: self.name.clone(),
            base_url: self.base_url.clone(),
            key_variable: self.key_variable.clone(),
        }
    }

    /// Tidies what the customer typed, and makes the id from the name when
    /// none was given.
    fn normalise(&mut self) {
        self.name = self.name.trim().to_string();
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        self.key_variable = self
            .key_variable
            .take()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        if self.id.trim().is_empty() {
            let slug: String = self
                .name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            self.id = slug.trim_matches('_').to_string();
            if self.id.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                self.id.insert(0, 's');
            }
        } else {
            self.id = self.id.trim().to_string();
        }
        let mut seen = Vec::new();
        for model in std::mem::take(&mut self.models) {
            let model = model.trim().to_string();
            if !model.is_empty() && !seen.contains(&model) {
                seen.push(model);
            }
        }
        self.models = seen;
    }

    fn problems(&self) -> Vec<String> {
        let name = if self.name.is_empty() {
            "A service"
        } else {
            &self.name
        };
        let mut problems = Vec::new();
        if self.name.is_empty() {
            problems.push("Give every service a name.".to_string());
        }
        if !is_identifier(&self.id, true) || RESERVED_SERVICE_IDS.contains(&self.id.as_str()) {
            problems.push(format!(
                "{name} needs another short name: lower-case letters, digits and _, and not openai, ollama or lmstudio."
            ));
        }
        if !(self.base_url.starts_with("https://") || self.base_url.starts_with("http://")) {
            problems.push(format!(
                "{name} needs the address of its API, starting with https:// or http://."
            ));
        }
        if let Some(variable) = &self.key_variable
            && !is_identifier(variable, false)
        {
            problems.push(format!(
                "{name}: the variable for the key may hold letters, digits and _ only. Enter the variable's name, not the key."
            ));
        }
        if self.models.is_empty() {
            problems.push(format!("{name} needs at least one model."));
        }
        problems
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupState {
    pub plans: Vec<PlanSetup>,
    /// Model services the customer added, reached through a tool.
    #[serde(default)]
    pub services: Vec<Service>,
    /// Command-line tools the customer added through a profile.
    #[serde(default)]
    pub profiles: Vec<crate::profile::Profile>,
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
            services: Vec::new(),
            profiles: Vec::new(),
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
        for service in &mut self.services {
            service.normalise();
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
        for plan in &enabled {
            if !(1..=100).contains(&plan.share_percent) {
                problems.push(format!(
                    "Set the share for {} between 1 and 100 percent.",
                    plan.tool.name()
                ));
            }
        }

        for (i, service) in self.services.iter().enumerate() {
            problems.extend(service.problems());
            if self.services[..i].iter().any(|s| s.id == service.id) {
                problems.push(format!(
                    "Two services have the short name {}. Give one of them another.",
                    service.id
                ));
            }
        }
        let carrier_chosen = ToolId::CARRIERS
            .iter()
            .any(|tool| self.plan(*tool).is_some_and(|p| p.enabled));
        if !self.services.is_empty() && !carrier_chosen {
            problems.push(
                "The services you added are reached through Codex or OpenCode. Choose one of the two as well."
                    .to_string(),
            );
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
                if choice.tool == ToolId::Other {
                    let named = choice.model.as_deref().unwrap_or_default();
                    let id = crate::tools::split_via(named).0.unwrap_or(named);
                    if !self.profiles.iter().any(|p| p.id == id) {
                        problems.push(
                            "The product owner uses a tool that is no longer among the tools you added."
                                .to_string(),
                        );
                    }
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
    fn normalise_adds_tools_missing_from_older_settings() {
        let mut s = SetupState::default();
        s.plans.retain(|p| p.tool != ToolId::Antigravity);
        s.normalise();
        assert!(s.plan(ToolId::Antigravity).is_some());
    }
}
