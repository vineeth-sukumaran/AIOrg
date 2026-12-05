//! Connector for Codex, OpenAI's command-line tool.
//!
//! Uses the documented non-interactive mode: `codex exec --json`, which
//! prints one JSON event per line. The prompt goes on standard input.
//! Reference: https://learn.chatgpt.com/docs/non-interactive-mode
//! Checked against codex-cli 0.155 (`exec --help`) and 0.167 (a real run).
//!
//! `codex exec` reuses the sign-in the customer already saved.

use std::path::PathBuf;

use serde_json::Value;

use super::{
    Connector, SessionRequest, SessionResult, ToolId, Usage, failure_detail, locate, process,
};
use crate::error::{EngineError, Result};

const NAME: &str = "Codex";

pub struct Codex {
    pub program: PathBuf,
}

impl Codex {
    pub fn locate() -> Result<Self> {
        Ok(Codex {
            program: locate(ToolId::Codex)?,
        })
    }
}

impl Connector for Codex {
    fn tool(&self) -> ToolId {
        ToolId::Codex
    }

    fn run(&self, request: &SessionRequest) -> Result<SessionResult> {
        let args = arguments(request);
        // Codex has no option for extra system instructions, so the role
        // card is placed before the prompt.
        let prompt = request.prompt_with_role_card();
        let output = process::run(
            &self.program,
            &args,
            Some(&request.workdir),
            &[],
            Some(&prompt),
            request.timeout,
        )?
        .ok_or_else(|| EngineError::Timeout {
            tool: NAME.to_string(),
            seconds: request.timeout.as_secs(),
        })?;

        match parse(&output.stdout) {
            Ok(result) => Ok(result),
            Err(e @ EngineError::ToolFailed { .. }) => Err(e),
            Err(parse_error) if output.success() => Err(parse_error),
            Err(_) => Err(EngineError::ToolFailed {
                tool: NAME.to_string(),
                message: failure_detail(&output),
            }),
        }
    }
}

/// The command-line arguments for one session. Without a prompt argument,
/// `codex exec` reads the prompt from standard input.
pub(crate) fn arguments(request: &SessionRequest) -> Vec<String> {
    let mut args = vec![
        "exec".to_string(),
        "--json".to_string(),
        "--skip-git-repo-check".to_string(),
        "-C".to_string(),
        request.workdir.display().to_string(),
    ];
    if let Some(model) = &request.model {
        args.push("--model".to_string());
        args.push(model.clone());
    }
    if request.write_access {
        args.push("--sandbox".to_string());
        args.push("workspace-write".to_string());
    }
    args
}

/// Codex sometimes reports a failure as the service's raw JSON reply. When
/// it does, this picks the sentence out of it.
fn readable(message: &str) -> String {
    serde_json::from_str::<Value>(message)
        .ok()
        .and_then(|reply| {
            reply
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| message.to_string())
}

/// Reads the JSON Lines stream that `codex exec --json` prints.
pub(crate) fn parse(stdout: &str) -> Result<SessionResult> {
    let mut text: Option<String> = None;
    let mut session_id = None;
    let mut usage = Usage::default();
    let mut failure: Option<String> = None;
    let mut events = 0usize;

    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Lines that are not JSON (for example a warning) are skipped.
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        events += 1;
        match event.get("type").and_then(Value::as_str) {
            Some("thread.started") => {
                session_id = event
                    .get("thread_id")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
            Some("item.completed") => {
                let item = event.get("item");
                let kind = item.and_then(|i| i.get("type")).and_then(Value::as_str);
                if kind == Some("agent_message")
                    && let Some(t) = item.and_then(|i| i.get("text")).and_then(Value::as_str)
                {
                    // The last agent message is the final answer.
                    text = Some(t.to_string());
                }
            }
            Some("turn.completed") => {
                let u = event.get("usage");
                let count = |key: &str| -> u64 {
                    u.and_then(|u| u.get(key))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                };
                usage.add(Usage {
                    input_tokens: count("input_tokens"),
                    output_tokens: count("output_tokens"),
                    cached_input_tokens: count("cached_input_tokens"),
                });
            }
            Some("turn.failed") => {
                failure = Some(readable(
                    event
                        .get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or("the turn failed"),
                ));
            }
            Some("error") => {
                failure = Some(readable(
                    event
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("the run reported an error"),
                ));
            }
            _ => {}
        }
    }

    if let Some(message) = failure {
        return Err(EngineError::ToolFailed {
            tool: NAME.to_string(),
            message,
        });
    }
    let text = text.ok_or_else(|| EngineError::BadOutput {
        tool: NAME.to_string(),
        message: if events == 0 {
            "no JSON events in the output".to_string()
        } else {
            "the run produced no final message".to_string()
        },
    })?;

    Ok(SessionResult {
        text,
        session_id,
        model: None,
        usage,
        cost_usd: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn request(write_access: bool, model: Option<&str>) -> SessionRequest {
        SessionRequest {
            prompt: "hello".into(),
            role_card: None,
            workdir: PathBuf::from("/work"),
            model: model.map(str::to_string),
            write_access,
            timeout: Duration::from_secs(5),
        }
    }

    const STREAM: &str = r#"{"type":"thread.started","thread_id":"0199a213-81c0-7800-8aa1-bbab2a035a53"}
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"item_0","type":"reasoning","text":"thinking"}}
{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"First draft."}}
{"type":"item.completed","item":{"id":"item_2","type":"agent_message","text":"READY"}}
{"type":"turn.completed","usage":{"input_tokens":24763,"cached_input_tokens":24448,"output_tokens":122,"reasoning_output_tokens":64}}"#;

    #[test]
    fn read_only_sessions_keep_the_default_sandbox() {
        assert_eq!(
            arguments(&request(false, None)),
            ["exec", "--json", "--skip-git-repo-check", "-C", "/work"]
        );
    }

    #[test]
    fn model_and_write_access_add_their_flags() {
        assert_eq!(
            arguments(&request(true, Some("gpt-example"))),
            [
                "exec",
                "--json",
                "--skip-git-repo-check",
                "-C",
                "/work",
                "--model",
                "gpt-example",
                "--sandbox",
                "workspace-write"
            ]
        );
    }

    #[test]
    fn parses_the_event_stream() {
        let r = parse(STREAM).unwrap();
        assert_eq!(r.text, "READY", "the last agent message wins");
        assert_eq!(
            r.session_id.as_deref(),
            Some("0199a213-81c0-7800-8aa1-bbab2a035a53")
        );
        assert_eq!(r.usage.input_tokens, 24763);
        assert_eq!(r.usage.cached_input_tokens, 24448);
        assert_eq!(r.usage.output_tokens, 122);
    }

    #[test]
    fn skips_lines_that_are_not_json() {
        let noisy = format!("warning: something\n{STREAM}\n");
        assert_eq!(parse(&noisy).unwrap().text, "READY");
    }

    #[test]
    fn reports_a_failed_turn() {
        let failed = r#"{"type":"thread.started","thread_id":"t"}
{"type":"turn.failed","error":{"message":"You have hit your usage limit."}}"#;
        let err = parse(failed).unwrap_err().to_string();
        assert!(err.contains("usage limit"), "{err}");
    }

    #[test]
    fn a_raw_service_reply_is_reduced_to_its_sentence() {
        // What codex-cli 0.155 printed when its default model was refused.
        let failed = r#"{"type":"thread.started","thread_id":"t"}
{"type":"error","message":"{\"type\":\"error\",\"status\":400,\"error\":{\"type\":\"invalid_request_error\",\"message\":\"The 'example' model is not supported when using Codex with a ChatGPT account.\",\"code\":\"model_not_found\"}}"}"#;
        assert_eq!(
            parse(failed).unwrap_err().to_string(),
            "Codex failed: The 'example' model is not supported when using Codex with a ChatGPT account."
        );
    }

    #[test]
    fn warnings_reported_as_items_do_not_fail_the_run() {
        // Newer versions report ignored settings as items of type "error".
        let stream = r#"{"type":"thread.started","thread_id":"t"}
{"type":"item.completed","item":{"id":"item_0","type":"error","message":"Codex is ignoring 1 unrecognized configuration setting."}}
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"READY"}}
{"type":"turn.completed","usage":{"input_tokens":22972,"cached_input_tokens":15360,"cache_write_input_tokens":0,"output_tokens":5,"reasoning_output_tokens":0}}"#;
        let r = parse(stream).unwrap();
        assert_eq!(r.text, "READY");
        assert_eq!(r.usage.input_tokens, 22972);
    }

    #[test]
    fn rejects_output_without_a_final_message() {
        assert!(matches!(
            parse("not json at all"),
            Err(EngineError::BadOutput { .. })
        ));
        assert!(matches!(
            parse(r#"{"type":"turn.started"}"#),
            Err(EngineError::BadOutput { .. })
        ));
    }
}
