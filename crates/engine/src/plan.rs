//! The plan the product owner and the customer agree before anything is
//! built: the features with their acceptance examples, the order to build
//! them in, the rules, and what the product's industry adds.
//!
//! The product owner writes the plan as JSON. The engine checks it, gives
//! every feature and example an id that later work links back to, and
//! records the customer's three approvals.
//!
//! Ids last. A feature keeps its id from one version of the plan to the
//! next, also when it is renamed; an example keeps its id as long as its
//! words stay the same; and an id that has been given out is never given
//! to anything else.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::chat::{Chat, Speaker};
use crate::error::{EngineError, Result};
use crate::ids;
use crate::time::format_utc;

/// One concrete case the customer can check a feature against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Example {
    /// For example `F-002-A1`.
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    /// For example `F-002`.
    pub id: String,
    pub name: String,
    pub description: String,
    pub examples: Vec<Example>,
    /// The highest example number this feature ever gave out, so that the
    /// number of a dropped example is not used again.
    #[serde(default)]
    pub last_example_number: u32,
}

/// Features built at the same time. Stages follow each other in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtraRole {
    pub title: String,
    pub why: String,
}

/// What the product's industry adds to the usual way of working. This is
/// the product owner's proposal; it counts only once the customer has
/// approved the rules.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Industry {
    pub name: String,
    pub why: String,
    /// Standards or regulations that may apply, by name.
    pub standards: Vec<String>,
    /// How careful the work has to be, in words.
    pub rigour: String,
    pub extra_roles: Vec<ExtraRole>,
    pub extra_evidence: Vec<String>,
}

/// The three things the customer approves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Part {
    Examples,
    Rollout,
    Rules,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Examples, Part::Rollout, Part::Rules];

    pub fn title(self) -> &'static str {
        match self {
            Part::Examples => "Features and acceptance examples",
            Part::Rollout => "Rollout order",
            Part::Rules => "Rules and industry",
        }
    }
}

/// Where the approved plan was saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// The commit that holds the plan.
    pub commit: String,
    /// False while the commit is only on this PC.
    pub on_github: bool,
    /// Why it is not on GitHub, when it is not.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// Counts the drafts: 1 for the first, one more for each redraft.
    pub version: u32,
    pub summary: String,
    pub industry: Industry,
    pub features: Vec<Feature>,
    pub rollout: Vec<Stage>,
    pub rules: Vec<String>,
    pub open_questions: Vec<String>,
    /// When the customer approved each part, in seconds since 1970.
    pub approved: BTreeMap<Part, u64>,
    pub drafted_at: u64,
    /// The tool and model that wrote this draft.
    pub drafted_by: String,
    pub saved: Option<Saved>,
    /// The highest feature number any version of this plan gave out, so
    /// that the number of a dropped feature is not used again.
    #[serde(default)]
    pub last_feature_number: u32,
}

/// The plan as the product owner writes it, before the engine has checked
/// it and given out ids.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Written {
    summary: String,
    industry: Industry,
    features: Vec<WrittenFeature>,
    rules: Vec<String>,
    open_questions: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct WrittenFeature {
    /// The feature's id in the plan before this one, when it was there.
    id: Option<String>,
    name: String,
    description: String,
    /// Features with the same stage number are built at the same time.
    stage: Option<u32>,
    examples: Vec<WrittenExample>,
}

/// An example as plain words, or copied from the plan before with its id.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum WrittenExample {
    Words(String),
    Copied {
        #[serde(default)]
        text: String,
    },
}

impl WrittenExample {
    fn words(self) -> String {
        match self {
            WrittenExample::Words(text) | WrittenExample::Copied { text } => text,
        }
    }
}

/// The number at the end of an id: 12 for `F-012`, 3 for `F-012-A3`.
fn number_of(id: &str) -> u32 {
    let digits = id.len() - id.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    id[id.len() - digits..].parse().unwrap_or(0)
}

/// Picks the JSON object out of an answer that may wrap it in a code
/// fence or put a sentence before or after it.
fn json_in(answer: &str) -> Option<&str> {
    let start = answer.find('{')?;
    let end = answer.rfind('}')?;
    (end > start).then(|| &answer[start..=end])
}

fn clean(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

impl Plan {
    /// Reads the product owner's answer into a checked plan. `previous` is
    /// the plan this one replaces, whose ids carry over.
    pub fn from_answer(
        answer: &str,
        version: u32,
        drafted_by: &str,
        previous: Option<&Plan>,
    ) -> Result<Plan> {
        let unreadable = |why: String| {
            EngineError::Rule(format!(
                "the product owner's plan could not be read: {why}. Draft it again."
            ))
        };
        let json = json_in(answer).ok_or_else(|| unreadable("it holds no plan".into()))?;
        let written: Written = serde_json::from_str(json).map_err(|e| unreadable(e.to_string()))?;

        let before: &[Feature] = previous.map_or(&[], |p| &p.features);
        let mut last_feature_number = previous.map_or(0, |p| {
            let highest = p.features.iter().map(|f| number_of(&f.id)).max();
            p.last_feature_number.max(highest.unwrap_or(0))
        });

        let mut features: Vec<Feature> = Vec::new();
        let mut taken: HashSet<String> = HashSet::new();
        let mut stage_of: Vec<(u32, String)> = Vec::new();
        for (index, f) in written.features.into_iter().enumerate() {
            let name = f.name.trim().to_string();
            if name.is_empty() {
                continue;
            }
            // The same feature as before: named by its id, or failing
            // that by its unchanged name.
            let named = f.id.as_deref().map(str::trim).unwrap_or_default();
            let same = before
                .iter()
                .find(|old| old.id == named && !taken.contains(&old.id))
                .or_else(|| {
                    before.iter().find(|old| {
                        old.name.eq_ignore_ascii_case(&name) && !taken.contains(&old.id)
                    })
                });
            let id = match same {
                Some(old) => old.id.clone(),
                None => {
                    last_feature_number += 1;
                    format!("F-{last_feature_number:03}")
                }
            };
            taken.insert(id.clone());

            // An example keeps its id while its words stay the same.
            let old_examples: &[Example] = same.map_or(&[], |old| &old.examples);
            let mut last_example_number = same.map_or(0, |old| {
                let highest = old.examples.iter().map(|e| number_of(&e.id)).max();
                old.last_example_number.max(highest.unwrap_or(0))
            });
            let mut examples: Vec<Example> = Vec::new();
            let words = clean(f.examples.into_iter().map(WrittenExample::words).collect());
            for text in words {
                let kept = old_examples
                    .iter()
                    .find(|old| old.text == text && examples.iter().all(|e| e.id != old.id));
                let example_id = match kept {
                    Some(old) => old.id.clone(),
                    None => {
                        last_example_number += 1;
                        format!("{id}-A{last_example_number}")
                    }
                };
                examples.push(Example {
                    id: example_id,
                    text,
                });
            }
            if examples.is_empty() {
                return Err(unreadable(format!(
                    "the feature \"{name}\" has no acceptance example"
                )));
            }
            // Without a stage, features follow each other in the order written.
            let stage = f.stage.filter(|s| *s > 0).unwrap_or(index as u32 + 1);
            stage_of.push((stage, id.clone()));
            features.push(Feature {
                id,
                name,
                description: f.description.trim().to_string(),
                examples,
                last_example_number,
            });
        }
        if features.is_empty() {
            return Err(unreadable("it lists no features".into()));
        }

        let mut by_stage: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for (stage, id) in stage_of {
            by_stage.entry(stage).or_default().push(id);
        }

        let mut industry = written.industry;
        industry.name = industry.name.trim().to_string();
        if industry.name.is_empty() {
            industry.name = "General software".to_string();
        }
        industry.standards = clean(industry.standards);
        industry.extra_evidence = clean(industry.extra_evidence);
        industry.extra_roles.retain(|r| !r.title.trim().is_empty());

        Ok(Plan {
            version,
            summary: written.summary.trim().to_string(),
            industry,
            features,
            rollout: by_stage
                .into_values()
                .map(|features| Stage { features })
                .collect(),
            rules: clean(written.rules),
            open_questions: clean(written.open_questions),
            approved: BTreeMap::new(),
            drafted_at: ids::now(),
            drafted_by: drafted_by.to_string(),
            saved: None,
            last_feature_number,
        })
    }

    pub fn feature(&self, id: &str) -> Option<&Feature> {
        self.features.iter().find(|f| f.id == id)
    }

    /// Records the customer's approval of one part.
    pub fn approve(&mut self, part: Part) {
        self.approved.entry(part).or_insert_with(ids::now);
    }

    pub fn fully_approved(&self) -> bool {
        Part::ALL.iter().all(|p| self.approved.contains_key(p))
    }

    /// The plan as it is written to the repository: without where it was
    /// saved, so saving again does not change the record.
    fn as_record(&self) -> Plan {
        Plan {
            saved: None,
            ..self.clone()
        }
    }

    /// The files that record this plan in the product's repository, as
    /// paths below the repository's top folder and their text.
    pub fn files(&self, chat: &Chat, approved_by: &str) -> Vec<(String, String)> {
        let mut files = vec![
            // The records read the same, byte for byte, on every PC,
            // whatever the customer's Git does with line endings.
            (
                "product/.gitattributes".to_string(),
                "* text eol=lf\n".to_string(),
            ),
            ("product/README.md".to_string(), README.to_string()),
            (
                "product/plan/plan.json".to_string(),
                serde_json::to_string_pretty(&self.as_record()).unwrap_or_default() + "\n",
            ),
            (
                "product/requirements/features.md".to_string(),
                self.features_page(),
            ),
            ("product/plan/rollout.md".to_string(), self.rollout_page()),
            ("product/rules.md".to_string(), self.rules_page()),
            (
                "product/records/approvals.md".to_string(),
                self.approvals_page(approved_by),
            ),
        ];
        files.push((
            "product/records/conversation.md".to_string(),
            conversation_page(chat),
        ));
        files
    }

    fn features_page(&self) -> String {
        let mut page = format!(
            "# Features and acceptance examples\n\nPlan version {}. Every feature and example has an id that later work links back to. A feature keeps its id from one version of the plan to the next, an example keeps its id as long as its words stay the same, and no id is ever given to anything else.\n\n{}\n",
            self.version, self.summary
        );
        for f in &self.features {
            page.push_str(&format!(
                "\n## {} {}\n\n{}\n\n",
                f.id, f.name, f.description
            ));
            page.push_str("| Id | Acceptance example |\n| --- | --- |\n");
            for e in &f.examples {
                page.push_str(&format!(
                    "| {} | {} |\n",
                    e.id,
                    e.text.replace('|', "\\|").replace('\n', " ")
                ));
            }
        }
        page
    }

    fn rollout_page(&self) -> String {
        let mut page = format!(
            "# Rollout order\n\nPlan version {}. Stages are built one after another. Features in the same stage are built at the same time.\n",
            self.version
        );
        for (n, stage) in self.rollout.iter().enumerate() {
            page.push_str(&format!("\n## Stage {}\n\n", n + 1));
            for id in &stage.features {
                let name = self
                    .feature(id)
                    .map(|f| f.name.as_str())
                    .unwrap_or_default();
                page.push_str(&format!("- {id} {name}\n"));
            }
        }
        page
    }

    fn rules_page(&self) -> String {
        let list = |items: &[String]| -> String {
            if items.is_empty() {
                "None.\n".to_string()
            } else {
                items.iter().map(|i| format!("- {i}\n")).collect()
            }
        };
        let i = &self.industry;
        let mut page = format!(
            "# Rules and industry\n\nPlan version {}.\n\n## Rules\n\n{}",
            self.version,
            list(&self.rules)
        );
        page.push_str(&format!("\n## Industry\n\n**{}.** {}\n", i.name, i.why));
        if !i.rigour.is_empty() {
            page.push_str(&format!("\nHow careful the work has to be: {}\n", i.rigour));
        }
        page.push_str(&format!(
            "\n### Standards that may apply\n\nProposed by the product owner and approved by the customer as a starting point. They have not been checked by an assessor.\n\n{}",
            list(&i.standards)
        ));
        page.push_str("\n### Extra roles\n\n");
        if i.extra_roles.is_empty() {
            page.push_str("None.\n");
        }
        for role in &i.extra_roles {
            page.push_str(&format!("- **{}.** {}\n", role.title, role.why));
        }
        page.push_str(&format!(
            "\n### Extra records\n\n{}",
            list(&i.extra_evidence)
        ));
        if !self.open_questions.is_empty() {
            page.push_str(&format!(
                "\n## Open questions\n\n{}",
                list(&self.open_questions)
            ));
        }
        page
    }

    fn approvals_page(&self, approved_by: &str) -> String {
        let mut page = format!(
            "# Approvals\n\nThe customer approved these parts of plan version {} in OmniForge. The commit that adds this page is made with the customer's own Git identity.\n\n| Approved | By | When (UTC) |\n| --- | --- | --- |\n",
            self.version
        );
        for part in Part::ALL {
            if let Some(at) = self.approved.get(&part) {
                page.push_str(&format!(
                    "| {} | {} | {} |\n",
                    part.title(),
                    approved_by,
                    format_utc(*at)
                ));
            }
        }
        page.push_str(&format!(
            "\nThe plan was drafted by the product owner seat ({}) on {}.\n",
            self.drafted_by,
            format_utc(self.drafted_at)
        ));
        page
    }
}

fn conversation_page(chat: &Chat) -> String {
    let mut page = String::from(
        "# Conversation with the customer\n\nThe conversation the plan was drafted from, as it stood when the plan was approved.\n",
    );
    for turn in &chat.turns {
        let who = match turn.speaker {
            Speaker::Customer => "Customer",
            Speaker::ProductOwner => "Product owner",
        };
        page.push_str(&format!(
            "\n## {who}, {}\n\n{}\n",
            format_utc(turn.at),
            turn.text.trim()
        ));
    }
    page
}

const README: &str = "\
# Product records

This folder is kept by OmniForge. It holds what was agreed and what was done for
this product, so that the work can be followed and checked later.

- `requirements/features.md`: the features and their acceptance examples, each with an id.
- `plan/rollout.md`: the order the features are built in.
- `plan/plan.json`: the same plan in a form programs can read.
- `rules.md`: the rules, and what the product's industry adds.
- `records/approvals.md`: what the customer approved, and when.
- `records/conversation.md`: the conversation the plan came from.

Change these through OmniForge, not by hand, so the records stay in step.
";

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"Here is the plan.

```json
{
  "summary": "A small to-do list for the command line.",
  "industry": {
    "name": "General software",
    "why": "A personal tool with no safety or legal duties.",
    "standards": [],
    "rigour": "Ordinary care.",
    "extra_roles": [],
    "extra_evidence": []
  },
  "features": [
    {"name": "Add a task", "description": "Save a new task.", "stage": 1,
     "examples": ["`add \"Buy milk\"` saves the task.", " "]},
    {"name": "List tasks", "description": "Show all tasks.", "stage": 2,
     "examples": ["`list` shows `1. [ ] Buy milk`."]},
    {"name": "Complete a task", "description": "Mark a task done.", "stage": 2,
     "examples": ["`complete 1` marks it done.", "`list` then shows `[x]`."]}
  ],
  "rules": ["Tasks are kept in one local file."],
  "open_questions": ["Where is the file kept?"]
}
```
"#;

    fn plan() -> Plan {
        Plan::from_answer(ANSWER, 1, "Codex, example", None).unwrap()
    }

    #[test]
    fn reads_a_plan_and_gives_out_ids() {
        let p = plan();
        assert_eq!(p.features.len(), 3);
        assert_eq!(p.features[1].id, "F-002");
        assert_eq!(p.features[2].examples[1].id, "F-003-A2");
        assert_eq!(
            p.features[0].examples.len(),
            1,
            "blank examples are dropped"
        );
        assert_eq!(p.industry.name, "General software");
        assert_eq!(p.open_questions.len(), 1);
    }

    #[test]
    fn features_in_the_same_stage_are_built_together() {
        let p = plan();
        assert_eq!(p.rollout.len(), 2);
        assert_eq!(p.rollout[0].features, ["F-001"]);
        assert_eq!(p.rollout[1].features, ["F-002", "F-003"]);
    }

    #[test]
    fn without_stages_features_follow_each_other() {
        let answer =
            r#"{"features":[{"name":"A","examples":["a"]},{"name":"B","examples":["b"]}]}"#;
        let p = Plan::from_answer(answer, 1, "x", None).unwrap();
        assert_eq!(p.rollout.len(), 2);
        assert_eq!(
            p.industry.name, "General software",
            "no industry means general"
        );
    }

    #[test]
    fn a_plan_that_cannot_be_checked_is_refused_with_the_reason() {
        let err = |answer: &str| {
            Plan::from_answer(answer, 1, "x", None)
                .unwrap_err()
                .to_string()
        };
        assert!(err("I could not write a plan.").contains("holds no plan"));
        assert!(err(r#"{"features":[]}"#).contains("lists no features"));
        assert!(
            err(r#"{"features":[{"name":"A","examples":[]}]}"#).contains("no acceptance example")
        );
        assert!(err("{ not json }").contains("could not be read"));
    }

    #[test]
    fn all_three_parts_must_be_approved() {
        let mut p = plan();
        p.approve(Part::Examples);
        p.approve(Part::Rollout);
        assert!(!p.fully_approved());
        p.approve(Part::Rules);
        assert!(p.fully_approved());
        let first = p.approved[&Part::Rules];
        p.approve(Part::Rules);
        assert_eq!(
            p.approved[&Part::Rules],
            first,
            "an approval keeps its first time"
        );
    }

    #[test]
    fn ids_last_from_one_version_to_the_next() {
        let first = Plan::from_answer(
            r#"{"features": [
                {"name": "Add a task", "examples": ["add saves it", "empty text is refused"]},
                {"name": "List tasks", "examples": ["list shows it"]},
                {"name": "Clear tasks", "examples": ["clear empties the list"]}
            ]}"#,
            1,
            "x",
            None,
        )
        .unwrap();
        let ids = |p: &Plan| -> Vec<String> {
            p.features
                .iter()
                .map(|f| {
                    let examples: Vec<&str> = f.examples.iter().map(|e| e.id.as_str()).collect();
                    format!("{} {}: {}", f.id, f.name, examples.join(" "))
                })
                .collect()
        };
        assert_eq!(
            ids(&first),
            [
                "F-001 Add a task: F-001-A1 F-001-A2",
                "F-002 List tasks: F-002-A1",
                "F-003 Clear tasks: F-003-A1",
            ]
        );

        // The redraft puts a new feature first, drops one, renames one by
        // its id, keeps one by its name only, drops an example and rewords
        // another. Examples copied with their id are read as well.
        let second = Plan::from_answer(
            r#"{"features": [
                {"name": "Search tasks", "examples": ["search finds it"]},
                {"id": "F-003", "name": "Purge tasks", "examples": [{"id": "F-003-A1", "text": "clear empties the list"}]},
                {"name": "add a task", "examples": ["empty text is refused", "add saves it and prints its number"]}
            ]}"#,
            2,
            "x",
            Some(&first),
        )
        .unwrap();
        assert_eq!(
            ids(&second),
            [
                "F-004 Search tasks: F-004-A1",
                "F-003 Purge tasks: F-003-A1",
                "F-001 add a task: F-001-A2 F-001-A3",
            ]
        );

        // What was dropped is not handed out again: not the feature F-002,
        // and not the example F-001-A1.
        let third = Plan::from_answer(
            r#"{"features": [
                {"id": "F-002", "name": "Sort tasks", "examples": ["sorted by date"]},
                {"id": "F-001", "name": "Add a task", "examples": ["add saves it"]},
                {"id": "F-001", "name": "Add twice", "examples": ["a second one"]}
            ]}"#,
            3,
            "x",
            Some(&second),
        )
        .unwrap();
        assert_eq!(
            ids(&third),
            [
                "F-005 Sort tasks: F-005-A1",
                "F-001 Add a task: F-001-A4",
                "F-006 Add twice: F-006-A1",
            ]
        );
        assert_eq!(third.last_feature_number, 6);
    }

    #[test]
    fn the_records_carry_ids_approvals_and_the_conversation() {
        let mut p = plan();
        for part in Part::ALL {
            p.approve(part);
        }
        let mut chat = Chat::default();
        chat.push_customer("I want a to-do list.");

        let files: BTreeMap<String, String> = p.files(&chat, "A Customer").into_iter().collect();
        assert_eq!(files.len(), 8);
        assert_eq!(files["product/.gitattributes"], "* text eol=lf\n");
        let features = &files["product/requirements/features.md"];
        assert!(features.contains("## F-002 List tasks"));
        assert!(features.contains("| F-003-A2 |"));
        assert!(
            files["product/plan/rollout.md"]
                .contains("## Stage 2\n\n- F-002 List tasks\n- F-003 Complete a task")
        );
        let approvals = &files["product/records/approvals.md"];
        assert!(approvals.contains("| Rollout order | A Customer | 20"));
        assert!(files["product/rules.md"].contains("have not been checked by an assessor"));
        assert!(files["product/records/conversation.md"].contains("I want a to-do list."));
        let json: Plan = serde_json::from_str(&files["product/plan/plan.json"]).unwrap();
        assert_eq!(json, p);
    }
}
