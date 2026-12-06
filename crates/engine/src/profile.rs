//! Profiles: how to run a command-line AI tool the app has no built-in
//! knowledge of.
//!
//! The customer names the tool's command. A model that has passed the
//! entrance test reads the tool's own help text and proposes a profile:
//! the arguments for one unattended run, how the prompt goes in and where
//! the answer comes out. The engine refuses a profile that switches the
//! tool's safety checks off, shows the customer the exact command, and
//! accepts the profile only after a test run answered.
//!
//! This version runs such tools read-only and cannot count what they use.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{EngineError, Result};

/// How the prompt reaches the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PromptVia {
    /// On standard input. Preferred: long text survives it on every system.
    Stdin,
    /// As the last argument.
    Argument,
}

/// Where the answer is in what the tool prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Output {
    /// Everything printed is the answer.
    Text,
    /// One JSON object; the answer is at this path, such as `result` or
    /// `choices.0.message.content`.
    Json { answer: String },
    /// One JSON object per line. The answer is at `answer` in the last
    /// line where `field` has the value `value`; with no field, in the
    /// last line that has the path at all.
    JsonLines {
        field: Option<String>,
        value: Option<String>,
        answer: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Short name used where a tool is kept: lower-case letters, digits, `_`.
    pub id: String,
    /// The name the customer sees.
    pub name: String,
    /// The program's name or full path.
    pub command: String,
    /// The arguments for one unattended run, without prompt and model.
    pub args: Vec<String>,
    /// The arguments that choose a model, with `{model}` for its name.
    pub model_args: Vec<String>,
    pub prompt: PromptVia,
    pub output: Output,
    /// Model names the customer can choose from, when known.
    pub models: Vec<String>,
}

/// Words in an argument that mean the tool's own safety checks would be
/// switched off. A profile with one of them is refused.
/// Where a profile's arguments take the prompt.
const PROMPT_PLACE: &str = "{prompt}";

const UNSAFE_WORDS: [&str; 8] = [
    "always-approve",
    "dangerous",
    "skip-permission",
    "bypass",
    "yolo",
    "no-sandbox",
    "full-auto",
    "--auto",
];

impl Profile {
    /// The arguments for one run with this model, without the prompt.
    pub fn arguments(&self, model: Option<&str>) -> Vec<String> {
        let mut args = self.args.clone();
        if let Some(model) = model {
            args.extend(self.model_args.iter().map(|a| a.replace("{model}", model)));
        }
        args
    }

    /// The arguments for one run with the prompt in them, for a tool that
    /// takes its prompt as an argument. The prompt goes where the profile
    /// says `{prompt}`. Without that it follows the tool's own arguments
    /// and comes before the ones that choose a model, so that an option
    /// such as `-p` at the end is followed by the prompt.
    pub fn arguments_with_prompt(&self, model: Option<&str>, prompt: &str) -> Vec<String> {
        let placed = self.args.iter().any(|a| a.contains(PROMPT_PLACE));
        let mut args: Vec<String> = self
            .args
            .iter()
            .map(|a| a.replace(PROMPT_PLACE, prompt))
            .collect();
        if !placed {
            args.push(prompt.to_string());
        }
        if let Some(model) = model {
            args.extend(self.model_args.iter().map(|a| a.replace("{model}", model)));
        }
        args
    }

    /// The command as the customer would type it, for them to read before
    /// they accept the profile.
    pub fn command_line(&self) -> String {
        let mut line = self.command.clone();
        let shown = match self.prompt {
            PromptVia::Stdin => self.arguments(Some("<model>")),
            PromptVia::Argument => self.arguments_with_prompt(Some("<model>"), "<the prompt>"),
        };
        for arg in shown {
            line.push(' ');
            if arg.contains(' ') {
                line.push_str(&format!("\"{arg}\""));
            } else {
                line.push_str(&arg);
            }
        }
        match self.prompt {
            PromptVia::Stdin => line.push_str("   (the prompt goes in on standard input)"),
            PromptVia::Argument => {}
        }
        line
    }

    /// Why this profile may not be used, if it may not.
    pub fn problem(&self) -> Option<String> {
        if self.name.trim().is_empty() || self.command.trim().is_empty() {
            return Some("the profile names no tool".into());
        }
        let id_ok = self
            .id
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase())
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !id_ok {
            return Some(
                "the profile's short name may hold lower-case letters, digits and _ only".into(),
            );
        }
        let all = self.args.iter().chain(&self.model_args);
        for arg in all {
            let lower = arg.to_lowercase();
            if let Some(word) = UNSAFE_WORDS.iter().find(|w| lower.contains(**w)) {
                return Some(format!(
                    "the option {arg} would switch off the tool's own safety checks ({word}). OmniForge does not run a tool that way"
                ));
            }
        }
        None
    }

    /// Reads the answer out of what the tool printed.
    pub fn answer(&self, stdout: &str) -> Option<String> {
        let found = match &self.output {
            Output::Text => Some(stdout.trim().to_string()),
            Output::Json { answer } => {
                let start = stdout.find('{')?;
                let end = stdout.rfind('}')?;
                let value: Value = serde_json::from_str(stdout.get(start..=end)?).ok()?;
                text_at(&value, answer)
            }
            Output::JsonLines {
                field,
                value,
                answer,
            } => stdout
                .lines()
                .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
                .filter(|event| match (field, value) {
                    (Some(field), Some(wanted)) => {
                        text_at(event, field).as_deref() == Some(wanted.as_str())
                    }
                    _ => true,
                })
                .filter_map(|event| text_at(&event, answer))
                .next_back(),
        };
        found.filter(|text| !text.trim().is_empty())
    }
}

/// The text at a dotted path in a JSON value. A number in the path is a
/// position in a list.
fn text_at(value: &Value, path: &str) -> Option<String> {
    let mut at = value;
    for step in path.split('.').filter(|s| !s.is_empty()) {
        at = match step.parse::<usize>() {
            Ok(index) if at.is_array() => at.get(index)?,
            _ => at.get(step)?,
        };
    }
    match at {
        Value::String(text) => Some(text.clone()),
        Value::Null | Value::Object(_) | Value::Array(_) => None,
        other => Some(other.to_string()),
    }
}

/// What the model is asked, with the tool's own help text.
pub fn request(command: &str, help: &[(String, String)]) -> String {
    let mut request = String::from(PROFILE_REQUEST);
    request.push_str(&format!("\nThe tool's command: {command}\n"));
    for (asked, text) in help {
        request.push_str(&format!("\nWhat `{asked}` prints:\n{text}\n"));
    }
    request
}

const PROFILE_REQUEST: &str = r#"A command-line AI agent tool is installed on this PC. Below is its own help text. Work out how to run it once, unattended, with a prompt, so that it prints the model's answer and exits. Do not run the tool and do not change files.

Answer with one JSON object and nothing else:
{"name": "", "help_for": [], "args": [], "model_args": [], "prompt": "stdin", "output": {"kind": "text"}, "models": []}

- "name": the tool's name as people know it.
- "help_for": if you first need the help text of a subcommand, name the subcommand here (for example ["run"]) and leave the rest empty. You will be asked again with that text.
- "args": the arguments for one unattended run, without the prompt and without a model. Prefer a machine-readable output format if the tool has one. Never include an option that switches off permission checks, approvals or a sandbox.
- "model_args": the arguments that choose a model, with {model} where its name goes, or [] if the tool has no such option.
- "prompt": "stdin" if the help text says the tool reads the prompt from standard input; prefer that, because a long prompt is safer there. Otherwise "argument": put {prompt} in "args" where the prompt goes, for example ["-p", "{prompt}", "--json"]. The tool is run as: the command, then "args", then "model_args".
- "output": {"kind": "text"} if the answer is printed as plain text. {"kind": "json", "answer": "path.to.text"} if one JSON object is printed. {"kind": "jsonl", "field": "type", "value": "text", "answer": "path.to.text"} if one JSON object is printed per line and the answer is in the lines where the field has that value.
- "models": model names the help text lists, if it lists any.
"#;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Proposed {
    name: String,
    help_for: Vec<String>,
    args: Vec<String>,
    model_args: Vec<String>,
    prompt: String,
    output: ProposedOutput,
    models: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ProposedOutput {
    kind: String,
    answer: String,
    field: String,
    value: String,
}

/// What the model answered: a profile, or the subcommand whose help it
/// needs first.
#[derive(Debug, PartialEq)]
pub enum Proposal {
    NeedsHelp(Vec<String>),
    Ready(Profile),
}

/// Reads the model's answer into a profile and checks it.
pub fn read(answer: &str, command: &str) -> Result<Proposal> {
    let unreadable = |why: String| {
        EngineError::Rule(format!(
            "the proposed profile could not be read: {why}. Try again"
        ))
    };
    let (Some(start), Some(end)) = (answer.find('{'), answer.rfind('}')) else {
        return Err(unreadable("it holds no profile".into()));
    };
    let proposed: Proposed = answer
        .get(start..=end)
        .and_then(|json| serde_json::from_str(json).ok())
        .ok_or_else(|| unreadable("it is not in the form asked for".into()))?;

    let help_for: Vec<String> = proposed
        .help_for
        .iter()
        .map(|s| s.trim().to_string())
        // A subcommand is a plain word; anything else is not run.
        .filter(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && !s.starts_with('-')
        })
        .collect();
    if proposed.args.is_empty() && !help_for.is_empty() {
        return Ok(Proposal::NeedsHelp(help_for));
    }

    let output = match proposed.output.kind.trim() {
        "json" if !proposed.output.answer.trim().is_empty() => Output::Json {
            answer: proposed.output.answer.trim().to_string(),
        },
        "jsonl" if !proposed.output.answer.trim().is_empty() => {
            let field = proposed.output.field.trim();
            let value = proposed.output.value.trim();
            Output::JsonLines {
                field: (!field.is_empty() && !value.is_empty()).then(|| field.to_string()),
                value: (!field.is_empty() && !value.is_empty()).then(|| value.to_string()),
                answer: proposed.output.answer.trim().to_string(),
            }
        }
        "text" | "" => Output::Text,
        other => {
            return Err(unreadable(format!(
                "it names an output of the kind {other}"
            )));
        }
    };
    let name = if proposed.name.trim().is_empty() {
        command.trim().to_string()
    } else {
        proposed.name.trim().to_string()
    };
    let mut id: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    id = id.trim_matches('_').to_string();
    if !id.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
        id.insert(0, 't');
    }
    let profile = Profile {
        id,
        name,
        command: command.trim().to_string(),
        args: proposed.args,
        model_args: proposed.model_args,
        prompt: if proposed.prompt.trim() == "argument" {
            PromptVia::Argument
        } else {
            PromptVia::Stdin
        },
        output,
        models: proposed
            .models
            .into_iter()
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .collect(),
    };
    match profile.problem() {
        Some(problem) => Err(EngineError::Rule(problem)),
        None => Ok(Proposal::Ready(profile)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(answer: &str) -> Profile {
        match read(answer, "mytool").unwrap() {
            Proposal::Ready(profile) => profile,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn reads_a_proposed_profile() {
        let p = ready(
            r#"Here it is:
            {"name": "My Tool 2", "args": ["ask", "--json"], "model_args": ["--model", "{model}"],
             "prompt": "stdin", "output": {"kind": "json", "answer": "reply.text"}, "models": [" fast ", ""]}"#,
        );
        assert_eq!(p.id, "my_tool_2");
        assert_eq!(p.arguments(None), ["ask", "--json"]);
        assert_eq!(
            p.arguments(Some("big")),
            ["ask", "--json", "--model", "big"]
        );
        assert_eq!(p.prompt, PromptVia::Stdin);
        assert_eq!(p.models, ["fast"]);
        assert_eq!(
            p.command_line(),
            "mytool ask --json --model <model>   (the prompt goes in on standard input)"
        );
        assert_eq!(
            p.answer(r#"note {"reply": {"text": " READY "}, "n": 1}"#)
                .as_deref(),
            Some(" READY ")
        );
    }

    #[test]
    fn a_prompt_given_as_an_argument_goes_where_the_profile_says() {
        // The place is named: the prompt goes exactly there.
        let placed = ready(
            r#"{"name": "T", "args": ["-p", "{prompt}", "--json"], "model_args": ["-m", "{model}"],
                "prompt": "argument", "output": {"kind": "text"}}"#,
        );
        assert_eq!(
            placed.arguments_with_prompt(Some("big"), "say hello"),
            ["-p", "say hello", "--json", "-m", "big"]
        );
        assert_eq!(
            placed.command_line(),
            "mytool -p \"<the prompt>\" --json -m <model>"
        );
        // No place named: the prompt follows the tool's own arguments, so
        // an option such as -p at their end is followed by the prompt and
        // not by the option that chooses a model.
        let last = ready(
            r#"{"name": "T", "args": ["--plain", "-p"], "model_args": ["-m", "{model}"],
                "prompt": "argument", "output": {"kind": "text"}}"#,
        );
        assert_eq!(
            last.arguments_with_prompt(Some("big"), "say hello"),
            ["--plain", "-p", "say hello", "-m", "big"]
        );
        assert_eq!(
            last.arguments_with_prompt(None, "say hello"),
            ["--plain", "-p", "say hello"]
        );
        // Grok Build's sign-off on every tool call is never accepted.
        let refused = read(
            r#"{"name": "T", "args": ["--always-approve", "-p"], "prompt": "argument", "output": {"kind": "text"}}"#,
            "mytool",
        )
        .unwrap_err()
        .to_string();
        assert!(refused.contains("always-approve"), "{refused}");
    }

    #[test]
    fn the_model_may_ask_for_a_subcommands_help_first() {
        let asked = read(
            r#"{"help_for": ["run", "--evil", "a b"], "args": []}"#,
            "mytool",
        )
        .unwrap();
        assert_eq!(asked, Proposal::NeedsHelp(vec!["run".to_string()]));
    }

    #[test]
    fn a_profile_that_switches_safety_off_is_refused() {
        for args in [
            r#"["run", "--dangerously-skip-permissions"]"#,
            r#"["exec", "--yolo"]"#,
            r#"["run", "--auto"]"#,
        ] {
            let answer = format!(r#"{{"name": "T", "args": {args}}}"#);
            let refused = read(&answer, "t").unwrap_err().to_string();
            assert!(refused.contains("safety checks"), "{refused}");
        }
        assert!(read("no profile here", "t").is_err());
        assert!(
            read(
                r#"{"name": "T", "args": ["x"], "output": {"kind": "xml"}}"#,
                "t"
            )
            .is_err()
        );
    }

    #[test]
    fn the_answer_is_found_in_text_and_in_lines_of_json() {
        let mut p = ready(r#"{"name": "T", "args": ["run"]}"#);
        assert_eq!(p.output, Output::Text);
        assert_eq!(p.answer("  hello \n").as_deref(), Some("hello"));
        assert_eq!(p.answer("   "), None);

        p.output = Output::JsonLines {
            field: Some("type".into()),
            value: Some("text".into()),
            answer: "part.text".into(),
        };
        let lines = r#"{"type":"step_start"}
{"type":"text","part":{"text":"first"}}
not json
{"type":"text","part":{"text":"READY"}}
{"type":"step_finish","part":{"text":"no"}}"#;
        assert_eq!(p.answer(lines).as_deref(), Some("READY"));

        p.output = Output::Json {
            answer: "choices.0.message.content".into(),
        };
        assert_eq!(
            p.answer(r#"{"choices":[{"message":{"content":"READY"}}]}"#)
                .as_deref(),
            Some("READY")
        );
        assert_eq!(p.answer(r#"{"choices":[]}"#), None);
    }
}
