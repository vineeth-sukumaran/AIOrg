//! Connector for the Antigravity command-line tool (`agy`), Google's agent
//! for Gemini models.
//!
//! Uses the documented headless mode with JSON Lines in both directions:
//! `agy --input-format stream-json --output-format stream-json`. The prompt
//! goes in as one message on standard input, and the run ends when the
//! input closes.
//! Reference: https://antigravity.google/docs/cli/headless/
//!
//! `agy` uses the sign-in the customer already saved. It has no option for
//! extra system instructions, so the role card is placed before the prompt.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::discovery::parse_utc;
use super::{
    Connector, Discovery, Limit, ModelInfo, SessionRequest, SessionResult, ToolId, Usage,
    failure_detail, locate, process, report,
};
use crate::error::{EngineError, Result};

const NAME: &str = "Antigravity";

pub struct Antigravity {
    pub program: PathBuf,
}

impl Antigravity {
    pub fn locate() -> Result<Self> {
        Ok(Antigravity {
            program: locate(ToolId::Antigravity)?,
        })
    }
}

impl Connector for Antigravity {
    fn tool(&self) -> ToolId {
        ToolId::Antigravity
    }

    fn run(&self, request: &SessionRequest) -> Result<SessionResult> {
        if let Some(service) = &request.service {
            return Err(EngineError::ToolFailed {
                tool: NAME.to_string(),
                message: format!("it cannot reach {}. Codex and OpenCode can.", service.name),
            });
        }
        let output = process::run(
            &self.program,
            &arguments(request),
            Some(&request.workdir),
            &[],
            Some(&input_line(request)),
            request.timeout,
        )?
        .ok_or_else(|| EngineError::Timeout {
            tool: NAME.to_string(),
            seconds: request.timeout.as_secs(),
        })?;

        // Unattended, Antigravity cannot ask before an action it is not
        // allowed, refuses it, and then ends the run without an answer.
        if let Some(refused) = refused_permission(&output.stderr) {
            return Err(EngineError::ToolFailed {
                tool: NAME.to_string(),
                message: format!(
                    "it wanted to use \"{refused}\", which it may not do in a session nobody watches, and stopped without an answer"
                ),
            });
        }

        match parse(&output.stdout) {
            Ok(result) => Ok(result),
            // The tool explained the failure itself; keep its words.
            Err(e @ EngineError::ToolFailed { .. }) => Err(e),
            Err(parse_error) if output.success() => Err(parse_error),
            Err(_) => Err(EngineError::ToolFailed {
                tool: NAME.to_string(),
                message: failure_detail(&output),
            }),
        }
    }

    /// `agy models` lists the models and `agy usage` the limits.
    fn discover(&self) -> Discovery {
        let mut found = Discovery::new(ToolId::Antigravity);
        found.not_reported.push("the name of your plan".to_string());

        match report(&self.program, &["models"]) {
            Some(out) if out.success() => {
                found.models = parse_models(&out.stdout);
                found.signed_in = Some(!found.models.is_empty());
            }
            Some(out) => found.problem = Some(failure_detail(&out)),
            None => found.problem = Some("agy did not answer".to_string()),
        }
        match report(&self.program, &["usage", "--json"]) {
            Some(out) if out.success() => found.limits = parse_usage(&out.stdout),
            Some(out) if found.problem.is_none() => found.problem = Some(failure_detail(&out)),
            _ => {}
        }
        if found.limits.is_empty() {
            found
                .not_reported
                .push("how much of the plan is left".to_string());
        }
        found
    }
}

/// Reads what `agy models` prints: one model per line, the name the tool
/// accepts, a tab, then the name it shows. Other lines are notices.
pub(crate) fn parse_models(stdout: &str) -> Vec<ModelInfo> {
    stdout
        .lines()
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            let (id, name) = (id.trim(), name.trim());
            (!id.is_empty() && !id.contains(' ')).then(|| ModelInfo {
                id: id.to_string(),
                name: if name.is_empty() { id } else { name }.to_string(),
                description: None,
                is_default: false,
            })
        })
        .collect()
}

/// Reads what `agy usage --json` prints: an envelope whose `response` holds
/// one limit per line as group, limit, percent left and reset time,
/// separated by tabs.
pub(crate) fn parse_usage(stdout: &str) -> Vec<Limit> {
    let table = serde_json::from_str::<Value>(stdout.trim())
        .ok()
        .and_then(|envelope| text_field(&envelope, "response"))
        // Without `--json` the same table is printed as it is.
        .unwrap_or_else(|| stdout.to_string());

    table
        .lines()
        .filter_map(|line| {
            let mut cells = line.split('\t').map(str::trim);
            let (group, limit, left) = (cells.next()?, cells.next()?, cells.next()?);
            let percent = left.strip_suffix('%')?.parse::<f64>().ok()?;
            let window = limit
                .trim_end_matches("Remaining")
                .trim()
                .trim_end_matches("Limit")
                .trim();
            Some(Limit {
                name: format!("{group}, {}", window.to_lowercase()),
                remaining_percent: Some(percent.clamp(0.0, 100.0)),
                resets_at: cells.next().and_then(parse_utc),
            })
        })
        .collect()
}

/// The command-line arguments for one session.
///
/// Without `--mode`, headless runs may change files on their own. `plan`
/// is the mode that does not, so it is used unless the session may write.
/// The permission Antigravity names when it refused an action because
/// nobody could be asked.
pub(crate) fn refused_permission(stderr: &str) -> Option<&str> {
    if !stderr.contains("auto-denied") {
        return None;
    }
    let after = stderr.split("required the \"").nth(1)?;
    after.split('"').next().filter(|name| !name.is_empty())
}

/// Settings for a session that may write, for this session only: files
/// inside the working folder may change, and commands run inside
/// Antigravity's sandbox. Checked on Windows with agy 1.5.25, where allow
/// rules were not honoured in unattended runs and "auto" mode was not
/// offered on every account.
const WRITE_SETTINGS: &str =
    r#"{"toolPermission":"proceed-in-sandbox","enableTerminalSandbox":true}"#;

pub(crate) fn arguments(request: &SessionRequest) -> Vec<String> {
    let mut args = vec![
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--mode".to_string(),
        if request.write_access {
            "accept-edits"
        } else {
            "plan"
        }
        .to_string(),
    ];
    if request.write_access {
        args.push("--sandbox".to_string());
        args.push("--settings".to_string());
        args.push(WRITE_SETTINGS.to_string());
    }
    if let Some(model) = &request.model {
        args.push("--model".to_string());
        args.push(model.clone());
    }
    args
}

/// The one line sent on standard input: a user message holding the prompt.
pub(crate) fn input_line(request: &SessionRequest) -> String {
    let message = json!({
        "event": "user",
        "message": { "content": request.prompt_with_role_card() },
    });
    format!("{message}\n")
}

/// Reads the JSON Lines stream that `agy --output-format stream-json`
/// prints. The last `result` event holds the answer.
pub(crate) fn parse(stdout: &str) -> Result<SessionResult> {
    let mut model = None;
    let mut started_conversation = None;
    let mut result: Option<Value> = None;
    let mut events = 0usize;

    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Lines that are not JSON (for example a notice) are skipped.
        let Ok(mut event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        events += 1;
        match event.get("event").and_then(Value::as_str) {
            Some("init") => {
                started_conversation = text_field(&event, "conversation_id");
                model = event.get("init").and_then(|i| text_field(i, "model"));
            }
            Some("result") => result = event.get_mut("result").map(Value::take),
            _ => {}
        }
    }

    let result = result.ok_or_else(|| EngineError::BadOutput {
        tool: NAME.to_string(),
        message: if events == 0 {
            "no JSON events in the output".to_string()
        } else {
            "the run ended without a result".to_string()
        },
    })?;

    let status = text_field(&result, "status").unwrap_or_default();
    if status != "SUCCESS" {
        let reason = text_field(&result, "error")
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| format!("the run ended with status {status}"));
        return Err(EngineError::ToolFailed {
            tool: NAME.to_string(),
            message: reason,
        });
    }

    let usage = result.get("usage");
    let count = |key: &str| -> u64 {
        usage
            .and_then(|u| u.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };

    Ok(SessionResult {
        text: text_field(&result, "response").unwrap_or_default(),
        session_id: text_field(&result, "conversation_id").or(started_conversation),
        model,
        usage: Usage {
            input_tokens: count("input_tokens"),
            // The tool's output count already includes its thinking.
            output_tokens: count("output_tokens"),
            cached_input_tokens: count("cache_read_tokens"),
        },
        cost_usd: None,
    })
}

fn text_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn request(write_access: bool, model: Option<&str>) -> SessionRequest {
        SessionRequest {
            prompt: "Say \"hi\"\non two lines".into(),
            role_card: None,
            workdir: PathBuf::from("."),
            model: model.map(str::to_string),
            write_access,
            network: false,
            service: None,
            profile: None,
            timeout: Duration::from_secs(5),
        }
    }

    // The shapes documented at antigravity.google/docs/cli/headless.
    const STREAM: &str = r#"{"event":"init","conversation_id":"055a398f-0000-4000-8000-000000000001","init":{"cwd":"/work","tools":["read_file"],"permission_mode":"plan","model":"gemini-example"}}
{"event":"step_update","step_update":{"conversation_id":"055a398f-0000-4000-8000-000000000001","step_index":0,"state":"DONE","step_type":"user_input"}}
{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"REA"}}
{"event":"result","result":{"conversation_id":"055a398f-0000-4000-8000-000000000001","status":"SUCCESS","response":"READY\n","duration_seconds":7.16,"num_turns":1,"usage":{"input_tokens":10415,"output_tokens":657,"thinking_tokens":616,"cache_read_tokens":8113,"total_tokens":11072}}}"#;

    #[test]
    fn a_refused_action_is_named() {
        let stderr = "jetski: no output produced — a tool required the \"write_file\" permission that headless mode cannot prompt for, so it was auto-denied. Add an allow-rule";
        assert_eq!(refused_permission(stderr), Some("write_file"));
        assert_eq!(refused_permission("warning: something else"), None);
    }

    #[test]
    fn writing_sessions_stay_in_the_sandbox() {
        let args = arguments(&request(true, None));
        assert_eq!(args[5], "accept-edits");
        assert!(args.contains(&"--sandbox".to_string()));
        assert!(args.last().unwrap().contains("proceed-in-sandbox"));
    }

    #[test]
    fn read_only_sessions_use_plan_mode() {
        assert_eq!(
            arguments(&request(false, None)),
            [
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--mode",
                "plan"
            ]
        );
    }

    #[test]
    fn write_access_and_model_change_the_arguments() {
        let args = arguments(&request(true, Some("gemini-example")));
        assert_eq!(
            args[4..],
            [
                "--mode",
                "accept-edits",
                "--sandbox",
                "--settings",
                WRITE_SETTINGS,
                "--model",
                "gemini-example"
            ]
        );
        assert!(
            !args.iter().any(|a| a == "--dangerously-skip-permissions"),
            "approvals are never switched off"
        );
    }

    #[test]
    fn the_prompt_travels_as_one_json_line() {
        let mut req = request(false, None);
        req.role_card = Some("Be brief.".into());
        let line = input_line(&req);
        assert!(line.ends_with('\n'));
        assert_eq!(line.trim_end().lines().count(), 1, "newlines are escaped");
        let event: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(event["event"], "user");
        let content = event["message"]["content"].as_str().unwrap();
        assert!(content.starts_with("Be brief."));
        assert!(content.ends_with("Say \"hi\"\non two lines"));
    }

    #[test]
    fn parses_the_event_stream() {
        let r = parse(STREAM).unwrap();
        assert_eq!(r.text, "READY\n");
        assert_eq!(
            r.session_id.as_deref(),
            Some("055a398f-0000-4000-8000-000000000001")
        );
        assert_eq!(r.model.as_deref(), Some("gemini-example"));
        assert_eq!(r.usage.input_tokens, 10415);
        assert_eq!(r.usage.cached_input_tokens, 8113);
        assert_eq!(r.usage.output_tokens, 657);
    }

    #[test]
    fn the_last_result_wins_and_other_lines_are_skipped() {
        let two = format!(
            "notice: something\n{STREAM}\n{}",
            r#"{"event":"result","result":{"status":"SUCCESS","response":"second"}}"#
        );
        assert_eq!(parse(&two).unwrap().text, "second");
    }

    #[test]
    fn reports_a_failed_run_with_the_tools_own_reason() {
        let failed =
            r#"{"event":"result","result":{"status":"ERROR","error":"authentication required"}}"#;
        let err = parse(failed).unwrap_err().to_string();
        assert_eq!(err, "Antigravity failed: authentication required");

        let bare = r#"{"event":"result","result":{"status":"CANCELED"}}"#;
        assert!(parse(bare).unwrap_err().to_string().contains("CANCELED"));
    }

    #[test]
    fn reads_the_model_list() {
        // As `agy models` 1.5 prints it.
        let listed = "Fetching available models...\ngemini-example-high\tGemini Example (High)\ngemini-example-low\tGemini Example (Low)\n";
        let models = parse_models(listed);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gemini-example-high");
        assert_eq!(models[0].name, "Gemini Example (High)");
        assert!(parse_models("authentication required").is_empty());
    }

    #[test]
    fn reads_the_limits() {
        // As `agy usage --json` 1.5 prints it.
        let json = r#"{"conversation_id":"","status":"SUCCESS","response":"Gemini Models\tWeekly Limit Remaining\t92%\t2026-12-12T18:59:01Z\nGemini Models\tFive Hour Limit Remaining\t100%\t2026-12-05T23:59:01Z\nClaude and GPT models\tWeekly Limit Remaining\t100%\t1970-01-01T00:00:00Z\n"}"#;
        let limits = parse_usage(json);
        assert_eq!(limits.len(), 3);
        assert_eq!(limits[0].name, "Gemini Models, weekly");
        assert_eq!(limits[0].remaining_percent, Some(92.0));
        assert_eq!(limits[0].resets_at, Some(1_797_101_941));
        assert_eq!(limits[1].name, "Gemini Models, five hour");
        assert_eq!(limits[2].resets_at, None, "1970 means no reset time");

        // The plain table reads the same.
        let plain = "Gemini Models\tWeekly Limit Remaining\t50%\t2026-12-12T18:59:01Z\n";
        assert_eq!(parse_usage(plain)[0].remaining_percent, Some(50.0));
        assert!(parse_usage("not signed in").is_empty());
    }

    #[test]
    fn rejects_output_without_a_result() {
        assert!(matches!(
            parse("authentication required"),
            Err(EngineError::BadOutput { .. })
        ));
        assert!(matches!(
            parse(r#"{"event":"init","conversation_id":"c","init":{}}"#),
            Err(EngineError::BadOutput { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_program_and_sends_the_prompt_on_stdin() {
        use std::os::unix::fs::PermissionsExt;

        // A stand-in that proves the message arrived on standard input.
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("agy");
        std::fs::write(
            &program,
            r#"#!/bin/sh
if grep -q '"event":"user"' ; then
  printf '{"event":"init","conversation_id":"c1","init":{}}\n{"event":"result","result":{"status":"SUCCESS","response":"got it","usage":{"input_tokens":5,"output_tokens":2}}}\n'
else
  echo "no input" >&2; exit 1
fi
"#,
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();

        let tool = Antigravity { program };
        let mut req = request(false, None);
        req.workdir = dir.path().to_path_buf();
        let result = tool.run(&req).unwrap();
        assert_eq!(result.text, "got it");
        assert_eq!(result.session_id.as_deref(), Some("c1"));
        assert_eq!(result.usage.output_tokens, 2);
    }
}
