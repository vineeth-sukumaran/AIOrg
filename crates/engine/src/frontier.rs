//! Finding the strongest model the customer has.
//!
//! A model that has passed the entrance test searches the web for each
//! maker's strongest model among those the customer's tools offer. The
//! engine checks every choice against what the tools really list. Between
//! makers, the choice is made by a blind comparison: the searching model
//! writes one task with a marking guide, each contender answers it, and
//! the answers are marked with the names hidden, so that no model can
//! favour its own maker by name. The task is written fresh each time, so
//! nothing of it is kept in the app.
//!
//! One task and one marker are a small sample. The result is a proposal
//! the customer confirms, not a ranking to rely on.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{EngineError, Result};
use crate::tools::{ToolId, Usage};

/// The models one tool offers, as it reported them.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    pub tool: ToolId,
    /// Each model's id as it is kept, and the name shown to people.
    pub models: Vec<(String, String)>,
    /// True for a tool that does not list its models. The searching model
    /// then names one, and the entrance test shows whether the tool
    /// really takes that name.
    pub open: bool,
}

/// A maker's strongest model that none of the customer's tools offers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Missing {
    pub maker: String,
    pub model: String,
    pub why: String,
}

/// One model in the comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contender {
    pub tool: ToolId,
    pub model: String,
    pub name: String,
    /// Why the searching model chose it, in its words.
    pub why: String,
    /// The page the searching model read.
    pub source: Option<String>,
    pub passed_test: bool,
    /// Guide points met in the blind comparison.
    pub points: Option<u32>,
    /// The marker's remark on the answer.
    pub note: Option<String>,
    pub seconds: Option<f64>,
    pub usage: Option<Usage>,
    /// Why this model has no marks, when it has none.
    pub problem: Option<String>,
}

/// The result of one search and comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    /// Seconds since 1970.
    pub at: u64,
    /// The tool and model that searched, wrote the task and marked.
    pub searched_by: String,
    pub task: Option<String>,
    pub guide: Vec<String>,
    pub contenders: Vec<Contender>,
    /// Position of the proposed model among the contenders.
    pub proposed: Option<usize>,
    /// Makers' strongest models that could not take part, because no tool
    /// the customer has offers them.
    #[serde(default)]
    pub missing: Vec<Missing>,
}

/// How many models are compared at most. Each costs two sessions.
pub const MOST_CONTENDERS: usize = 4;

/// What the searching model is asked first.
pub fn search_request(offered: &[Offered]) -> String {
    let mut request = String::from(SEARCH_REQUEST);
    for tool in offered {
        request.push_str(&format!("\nTool: {}\n", tool.tool.name()));
        for (id, name) in &tool.models {
            request.push_str(&format!("- {id}: {name}\n"));
        }
        if tool.open {
            request.push_str(
                "- (This tool does not list its models. Give the name its maker's documentation uses for this tool's model option.)\n",
            );
        }
    }
    request
}

const SEARCH_REQUEST: &str = r#"Use web search. For each tool below, find which of its listed models is its maker's strongest general model today, going by the maker's own pages. Where a tool lists models of more than one maker, choose one model for each maker. Choose only ids that are listed, written exactly as listed. Do not run commands and do not change files.

Answer with one JSON object and nothing else:
{"choices": [{"tool": "the tool's name as listed", "model": "the id as listed", "why": "one sentence", "source": "the address of the page you read"}], "missing": [{"maker": "", "model": "", "why": "one sentence"}]}

Under "missing", name a maker's strongest model when none of the tools lists it, so that the customer learns it could not take part.

If you cannot search the web in this session, answer {"choices": [], "problem": "why not"} and do not guess.
"#;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Searched {
    choices: Vec<Choice>,
    missing: Vec<Missing>,
    problem: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Choice {
    tool: String,
    model: String,
    why: String,
    source: String,
}

fn json_in<T: for<'a> Deserialize<'a>>(answer: &str, what: &str) -> Result<T> {
    let unreadable =
        |why: String| EngineError::Rule(format!("{what} could not be read: {why}. Try again"));
    let start = answer.find('{');
    let end = answer.rfind('}');
    let (Some(start), Some(end)) = (start, end) else {
        return Err(unreadable(
            "it holds no answer in the form asked for".into(),
        ));
    };
    if end < start {
        return Err(unreadable(
            "it holds no answer in the form asked for".into(),
        ));
    }
    serde_json::from_str(&answer[start..=end]).map_err(|e| unreadable(e.to_string()))
}

/// Reads the search answer and keeps only choices the tools really offer.
/// A model the searching model made up, or one from a tool the customer
/// did not choose, is dropped.
pub fn read_search(answer: &str, offered: &[Offered]) -> Result<(Vec<Contender>, Vec<Missing>)> {
    let searched: Searched = json_in(answer, "the search result")?;
    let missing: Vec<Missing> = searched
        .missing
        .into_iter()
        .filter(|m| !m.model.trim().is_empty())
        .take(6)
        .collect();
    if searched.choices.is_empty() {
        let why = if searched.problem.trim().is_empty() {
            "it named no model".to_string()
        } else {
            searched.problem.trim().to_string()
        };
        return Err(EngineError::Rule(format!(
            "the search for the strongest models gave nothing: {why}"
        )));
    }
    let mut found: Vec<Contender> = Vec::new();
    for choice in searched.choices {
        let Some(tool) = offered
            .iter()
            .find(|o| o.tool.name().eq_ignore_ascii_case(choice.tool.trim()))
        else {
            continue;
        };
        let named = choice.model.trim();
        // A tool that lists no models takes a name on trust for now; the
        // entrance test shows whether the tool accepts it.
        let plain_name = !named.is_empty()
            && named.len() <= 80
            && named
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_:/[]".contains(c));
        let listed = tool.models.iter().find(|(id, _)| id == named).cloned();
        let Some((id, name)) = listed
            .or_else(|| (tool.open && plain_name).then(|| (named.to_string(), named.to_string())))
        else {
            continue;
        };
        let (id, name) = (&id, &name);
        if found.iter().any(|c| c.tool == tool.tool && &c.model == id) {
            continue;
        }
        let source = choice.source.trim();
        found.push(Contender {
            tool: tool.tool,
            model: id.clone(),
            name: name.clone(),
            why: choice.why.trim().to_string(),
            source: (source.starts_with("https://") || source.starts_with("http://"))
                .then(|| source.to_string()),
            passed_test: false,
            points: None,
            note: None,
            seconds: None,
            usage: None,
            problem: None,
        });
        if found.len() == MOST_CONTENDERS {
            break;
        }
    }
    if found.is_empty() {
        return Err(EngineError::Rule(
            "the search named only models your tools do not offer".into(),
        ));
    }
    Ok((found, missing))
}

/// The task the contenders answer, with how it is marked.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Task {
    pub task: String,
    pub guide: Vec<String>,
}

pub const TASK_REQUEST: &str = r#"Write one task to compare how well several AI models would do the work of a product owner for software. It must be answerable in text alone in under 600 words, need careful reasoning rather than recall, and come with a marking guide of five to eight points that a marker can each check as met or not met. Do not make it about a real company or a current event, and do not use web search.

Answer with one JSON object and nothing else:
{"task": "the task as the models will read it", "guide": ["a point to check", "another point"]}
"#;

pub fn read_task(answer: &str) -> Result<Task> {
    let mut task: Task = json_in(answer, "the task for the comparison")?;
    task.task = task.task.trim().to_string();
    task.guide.retain(|point| !point.trim().is_empty());
    if task.task.is_empty() || task.guide.len() < 3 {
        return Err(EngineError::Rule(
            "the task for the comparison could not be read: it has no task or too short a marking guide. Try again".into(),
        ));
    }
    Ok(task)
}

/// What each contender is asked.
pub fn answer_request(task: &Task) -> String {
    format!(
        "{}\n\nAnswer in at most 600 words. Do not use web search, do not run commands and do not change files.",
        task.task
    )
}

/// The letter an answer is marked under: A, B, C and so on.
pub fn label(position: usize) -> String {
    char::from(b'A' + (position % 26) as u8).to_string()
}

/// What the marker is asked. The answers are in the order given; the
/// caller mixes them so the marker cannot tell whose is whose.
pub fn judge_request(task: &Task, answers: &[String]) -> String {
    let mut request = String::from(JUDGE_REQUEST);
    request.push_str(&format!(
        "\nThe task:\n{}\n\nThe marking guide:\n",
        task.task
    ));
    for (i, point) in task.guide.iter().enumerate() {
        request.push_str(&format!("{}. {point}\n", i + 1));
    }
    for (i, answer) in answers.iter().enumerate() {
        request.push_str(&format!("\nAnswer {}:\n{}\n", label(i), answer.trim()));
    }
    request
}

const JUDGE_REQUEST: &str = r#"Mark the answers below against the marking guide. The answers are labelled with letters and you are not told who wrote them. For each answer, say for every point of the guide whether the answer fully meets it. Be strict, and treat all answers alike. Do not use web search.

Answer with one JSON object and nothing else:
{"marks": [{"answer": "A", "met": [true, false], "note": "one sentence on this answer"}]}
"met" has one entry for each point of the guide, in the guide's order.
"#;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Judged {
    marks: Vec<Mark>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Mark {
    answer: String,
    met: Vec<Value>,
    note: String,
}

/// Reads the marks: for each answer in the order it was shown, the points
/// met and the marker's remark. An answer the marker left out has none.
pub fn read_marks(
    answer: &str,
    answers: usize,
    guide_points: usize,
) -> Result<Vec<Option<(u32, String)>>> {
    let judged: Judged = json_in(answer, "the marking")?;
    let mut marks = vec![None; answers];
    for mark in judged.marks {
        let Some(position) = (0..answers).find(|i| label(*i) == mark.answer.trim().to_uppercase())
        else {
            continue;
        };
        let met = mark
            .met
            .iter()
            .take(guide_points)
            .filter(|v| v.as_bool() == Some(true))
            .count() as u32;
        marks[position] = Some((met, mark.note.trim().to_string()));
    }
    if marks.iter().all(Option::is_none) {
        return Err(EngineError::Rule(
            "the marking could not be read: it marks none of the answers. Try again".into(),
        ));
    }
    Ok(marks)
}

/// The order in which the answers are shown to the marker: a turn of the
/// list that depends on `seed`, so the first contender is not always A.
pub fn shown_order(count: usize, seed: u64) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    let turn = (seed % count as u64) as usize;
    let mut order: Vec<usize> = (0..count).map(|i| (i + turn) % count).collect();
    if seed % 2 == 1 {
        order.reverse();
    }
    order
}

/// The contender to propose: passed the entrance test and has the most
/// points; between equals, the faster one.
pub fn propose(contenders: &[Contender]) -> Option<usize> {
    contenders
        .iter()
        .enumerate()
        .filter(|(_, c)| c.passed_test && c.problem.is_none())
        .max_by(|(_, a), (_, b)| {
            a.points.unwrap_or(0).cmp(&b.points.unwrap_or(0)).then(
                b.seconds
                    .unwrap_or(f64::MAX)
                    .total_cmp(&a.seconds.unwrap_or(f64::MAX)),
            )
        })
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered() -> Vec<Offered> {
        vec![
            Offered {
                tool: ToolId::Codex,
                models: vec![
                    ("sol".into(), "Sol".into()),
                    ("astra".into(), "Astra".into()),
                ],
                open: false,
            },
            Offered {
                tool: ToolId::Antigravity,
                models: vec![("neon-high".into(), "Neon (High)".into())],
                open: false,
            },
        ]
    }

    #[test]
    fn the_search_request_lists_every_offered_model() {
        let request = search_request(&offered());
        assert!(request.contains("Tool: Codex\n- sol: Sol\n- astra: Astra\n"));
        assert!(request.contains("Tool: Antigravity\n- neon-high: Neon (High)\n"));
    }

    #[test]
    fn only_models_the_tools_offer_are_kept() {
        let answer = r#"Here: {"choices": [
            {"tool": "codex", "model": "astra", "why": "Most capable.", "source": "https://maker.example/models"},
            {"tool": "Codex", "model": "astra-ultra-max", "why": "Made up.", "source": "x"},
            {"tool": "Claude Code", "model": "big", "why": "Not chosen by the customer.", "source": ""},
            {"tool": "Antigravity", "model": "neon-high", "why": "Flagship.", "source": "javascript:alert(1)"},
            {"tool": "Codex", "model": "astra", "why": "Twice.", "source": ""}
        ]}"#;
        let (found, missing) = read_search(answer, &offered()).unwrap();
        assert!(missing.is_empty());
        let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Astra", "Neon (High)"]);
        assert_eq!(
            found[0].source.as_deref(),
            Some("https://maker.example/models")
        );
        // An address that is not a web page is not shown as a source.
        assert_eq!(found[1].source, None);
    }

    #[test]
    fn a_tool_without_a_list_takes_a_named_model_and_unreachable_ones_are_told() {
        let mut tools = offered();
        tools.push(Offered {
            tool: ToolId::ClaudeCode,
            models: Vec::new(),
            open: true,
        });
        assert!(
            search_request(&tools)
                .contains("Tool: Claude Code\n- (This tool does not list its models.")
        );

        let answer = r#"{"choices": [
            {"tool": "Claude Code", "model": "big-model-5", "why": "The maker's flagship.", "source": "https://maker.example"},
            {"tool": "Claude Code", "model": "rm -rf / ; echo", "why": "Not a model name.", "source": ""},
            {"tool": "Codex", "model": "big-model-5", "why": "Not listed by this tool.", "source": ""}],
          "missing": [{"maker": "Other Maker", "model": "Giant 9", "why": "No tool here offers it."}, {"maker": "x", "model": " "}]}"#;
        let (found, missing) = read_search(answer, &tools).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].tool, found[0].model.as_str()),
            (ToolId::ClaudeCode, "big-model-5")
        );
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].model, "Giant 9");
    }

    #[test]
    fn a_search_that_found_nothing_says_why() {
        let none = read_search(
            r#"{"choices": [], "problem": "no web search here"}"#,
            &offered(),
        );
        assert!(none.unwrap_err().to_string().contains("no web search here"));
        let invented = read_search(
            r#"{"choices": [{"tool": "Codex", "model": "x"}]}"#,
            &offered(),
        );
        assert!(invented.unwrap_err().to_string().contains("do not offer"));
        assert!(read_search("I think Astra.", &offered()).is_err());
    }

    #[test]
    fn the_marker_sees_letters_and_the_marks_come_back_in_order() {
        let task = read_task(r#"{"task": " Plan it. ", "guide": ["a", "b", " ", "c"]}"#).unwrap();
        assert_eq!(task.guide, ["a", "b", "c"]);
        let request = judge_request(&task, &["first".into(), "second".into()]);
        assert!(request.contains("1. a\n2. b\n3. c\n"));
        assert!(request.contains("Answer A:\nfirst\n"));
        assert!(request.contains("Answer B:\nsecond\n"));

        let marks = read_marks(
            r#"{"marks": [{"answer": "b", "met": [true, true, false, true], "note": "Good."},
                          {"answer": "Z", "met": [true]}]}"#,
            2,
            3,
        )
        .unwrap();
        // Only the guide's three points count, and A was left out.
        assert_eq!(marks, [None, Some((2, "Good.".to_string()))]);
        assert!(read_marks(r#"{"marks": []}"#, 2, 3).is_err());
        assert!(read_task(r#"{"task": "x", "guide": ["only one"]}"#).is_err());
    }

    #[test]
    fn the_order_shown_depends_on_the_seed_and_keeps_everyone() {
        assert_eq!(shown_order(3, 0), [0, 1, 2]);
        assert_eq!(shown_order(3, 4), [1, 2, 0]);
        assert_eq!(shown_order(3, 5), [1, 0, 2]);
        assert!(shown_order(0, 7).is_empty());
    }

    #[test]
    fn the_most_points_win_and_speed_breaks_a_tie() {
        let contender = |points: u32, seconds: f64, passed: bool| Contender {
            tool: ToolId::Codex,
            model: "m".into(),
            name: "M".into(),
            why: String::new(),
            source: None,
            passed_test: passed,
            points: Some(points),
            note: None,
            seconds: Some(seconds),
            usage: None,
            problem: None,
        };
        let list = [
            contender(6, 90.0, true),
            contender(7, 80.0, false),
            contender(6, 40.0, true),
            contender(5, 10.0, true),
        ];
        // The one with 7 did not pass the entrance test.
        assert_eq!(propose(&list), Some(2));
        assert_eq!(propose(&[]), None);
    }
}
