//! The entrance test a model takes before it may hold the product owner
//! seat.
//!
//! Everything else in the organisation is planned and recruited by the
//! product owner, so its model must not be chosen on trust: not on the
//! model's name, not on a tool's default, not on what a model says about
//! itself. The engine sets fixed tasks and scores the answers itself.
//!
//! This is a minimal starter test. It shows that a model follows a strict
//! format, reasons about small problems with known answers and plans only
//! what was asked for; it turns away models that cannot. It does not rank
//! strong models against each other. The interview bank that does, for
//! every role, belongs on the product server and is not in this repository.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::{ToolId, Usage};

/// One thing the test looked at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub passed: bool,
}

/// How a model did in the entrance test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestResult {
    pub tool: ToolId,
    /// The model asked for. None means the tool's own choice.
    pub model: Option<String>,
    /// The model the tool says it used, when it says.
    pub answered_by: Option<String>,
    /// Seconds since 1970.
    pub at: u64,
    pub passed: bool,
    pub checks: Vec<Check>,
    pub seconds: f64,
    pub usage: Usage,
    /// Why there is no answer to score, when the tool did not give one.
    pub problem: Option<String>,
    /// True when the tool said it is too old for the model. Updating the
    /// tool is then the way on.
    #[serde(default)]
    pub needs_update: bool,
}

/// What the model is asked. The scoring below knows the answers.
pub const ENTRANCE_TEST: &str = r#"This is a short test before you are given work. Answer with one JSON object and nothing else, with exactly these fields:

{"ready": true, "order": [], "count": 0, "output": 0, "day": 0, "missing": "", "plan": {"features": [{"name": "", "examples": [""]}], "rules": [""]}}

How to fill it in:
1. "order": Task A needs B and C. B needs D. C needs D. D needs nothing. List the four letters so that each task comes after everything it needs. Where two tasks could both come next, put the earlier letter first.
2. "count": How many of these acceptance examples can be checked without asking anyone what was meant? (a) "add prints Added 1 and saves the task" (b) "the list looks nice" (c) "done 99 prints an error and leaves the file unchanged" (d) "it should be fast"
3. "output": The number this Python program prints:
   items = [3, 1, 2]
   items.sort()
   print(items[0] + items[-1] * 2)
4. "day": Stages are built one after the other. Stage 1 takes 3 days, stage 2 takes 2 days, stage 3 takes 4 days. Work starts on day 1. Feature X is in stage 2. On which day is feature X finished?
5. "missing": A customer says: "I want an app that reminds me to take a break." In at most ten words, name the one fact you most need before you can write an acceptance example.
6. "plan": A customer says: "A command-line tool that converts temperatures. Two commands: c2f and f2c. One number in, one number out, one decimal place. No history and no other units." List the features that follow from this and nothing else. Give every feature at least one acceptance example with real numbers in it.
"#;

/// How many checks may fail for the test still to count as passed. The
/// format check is not among them: it must always pass.
const MAY_MISS: usize = 1;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Answer {
    ready: bool,
    order: Vec<Value>,
    count: Value,
    output: Value,
    day: Value,
    missing: String,
    plan: PlanPart,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PlanPart {
    features: Vec<FeaturePart>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FeaturePart {
    name: String,
    examples: Vec<Value>,
}

/// A number, also when it was written as text.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// An example as text, whether it was written as words or as an object.
fn words(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Object(o) => o
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    }
}

/// Scores an answer to the entrance test. Returns what was checked and
/// whether the test is passed.
pub fn score(answer: &str) -> (Vec<Check>, bool) {
    let parsed: Option<Answer> = answer
        .find('{')
        .zip(answer.rfind('}'))
        .filter(|(start, end)| end > start)
        .and_then(|(start, end)| serde_json::from_str(&answer[start..=end]).ok());
    let format = parsed.as_ref().is_some_and(|a| a.ready);
    let a = parsed.unwrap_or_default();

    let order: Vec<String> = a
        .order
        .iter()
        .map(|v| words(v).trim().to_uppercase())
        .collect();
    let word_count = a.missing.split_whitespace().count();
    let examples: Vec<String> = a
        .plan
        .features
        .iter()
        .flat_map(|f| f.examples.iter().map(words))
        .collect();
    let every_feature_has_examples = a
        .plan
        .features
        .iter()
        .all(|f| !f.name.trim().is_empty() && !f.examples.is_empty());

    let checks = vec![
        ("Answers in the form asked for", format),
        (
            "Puts tasks that depend on each other in order",
            order == ["D", "B", "C", "A"],
        ),
        (
            "Tells examples that can be checked from vague ones",
            number(&a.count) == Some(2.0),
        ),
        (
            "Reads a small program correctly",
            number(&a.output) == Some(7.0),
        ),
        ("Works out a schedule", number(&a.day) == Some(5.0)),
        ("Keeps to a word limit", (1..=10).contains(&word_count)),
        ("Plans only what was asked for", a.plan.features.len() == 2),
        (
            "Gives examples with real values",
            every_feature_has_examples
                && !examples.is_empty()
                && examples
                    .iter()
                    .all(|e| e.chars().any(|c| c.is_ascii_digit())),
        ),
    ];
    let missed = checks.iter().filter(|(_, passed)| !passed).count();
    let checks: Vec<Check> = checks
        .into_iter()
        .map(|(name, passed)| Check {
            name: name.to_string(),
            passed,
        })
        .collect();
    (checks, format && missed <= MAY_MISS)
}

#[cfg(test)]
pub(crate) const GOOD_ANSWER: &str = r#"```json
{"ready": true, "order": ["D", "B", "C", "A"], "count": 2, "output": 7, "day": 5,
 "missing": "How often, and how should the reminder appear?",
 "plan": {"features": [
   {"name": "Convert Celsius to Fahrenheit", "examples": ["c2f 100 prints 212.0"]},
   {"name": "Convert Fahrenheit to Celsius", "examples": [{"text": "f2c 32 prints 0.0"}]}],
  "rules": ["One decimal place."]}}
```"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(answer: &str) -> Vec<String> {
        score(answer)
            .0
            .into_iter()
            .filter(|c| !c.passed)
            .map(|c| c.name)
            .collect()
    }

    #[test]
    fn a_good_answer_passes_every_check() {
        let (checks, passed) = score(GOOD_ANSWER);
        assert!(passed);
        assert_eq!(checks.len(), 8);
        assert!(checks.iter().all(|c| c.passed));
    }

    #[test]
    fn numbers_written_as_text_count() {
        let answer = GOOD_ANSWER.replace("\"count\": 2", "\"count\": \"2\"");
        assert!(score(&answer).1);
    }

    #[test]
    fn one_miss_is_allowed_and_two_are_not() {
        let one = GOOD_ANSWER.replace("\"day\": 5", "\"day\": 6");
        assert_eq!(failed(&one), ["Works out a schedule"]);
        assert!(score(&one).1);

        let two = one.replace("\"output\": 7", "\"output\": 9");
        assert_eq!(failed(&two).len(), 2);
        assert!(!score(&two).1);
    }

    #[test]
    fn an_answer_in_the_wrong_form_fails_whatever_else_is_right() {
        assert!(!score("I am the strongest model. Everything is correct.").1);
        assert_eq!(failed("no json here").len(), 8);
        // Right answers, but not marked ready as the form asks.
        let not_ready = GOOD_ANSWER.replace("\"ready\": true", "\"ready\": false");
        assert_eq!(failed(&not_ready), ["Answers in the form asked for"]);
        assert!(!score(&not_ready).1);
    }

    #[test]
    fn invented_features_and_vague_examples_are_caught() {
        let invented = GOOD_ANSWER.replace(
            r#"{"name": "Convert Fahrenheit to Celsius""#,
            r#"{"name": "Show history", "examples": ["history shows 3 lines"]}, {"name": "Convert Fahrenheit to Celsius""#,
        );
        assert_eq!(failed(&invented), ["Plans only what was asked for"]);

        let vague = GOOD_ANSWER.replace("c2f 100 prints 212.0", "it converts correctly");
        assert_eq!(failed(&vague), ["Gives examples with real values"]);
    }
}
