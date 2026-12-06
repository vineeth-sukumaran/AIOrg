//! Connector for Claude Code, Anthropic's command-line tool.
//!
//! Uses the documented non-interactive mode: `claude -p --output-format json`
//! with the prompt on standard input.
//! Reference: https://code.claude.com/docs/en/headless
//!
//! `--bare` is deliberately not used: bare mode ignores the customer's
//! subscription sign-in and requires an API key.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    Connector, Discovery, SessionRequest, SessionResult, ToolId, Usage, failure_detail, locate,
    process, report,
};
use crate::error::{EngineError, Result};
use crate::ids;

const NAME: &str = "Claude Code";

pub struct ClaudeCode {
    pub program: PathBuf,
}

impl ClaudeCode {
    pub fn locate() -> Result<Self> {
        Ok(ClaudeCode {
            program: locate(ToolId::ClaudeCode)?,
        })
    }
}

impl Connector for ClaudeCode {
    fn tool(&self) -> ToolId {
        ToolId::ClaudeCode
    }

    fn run(&self, request: &SessionRequest) -> Result<SessionResult> {
        if let Some(service) = &request.service {
            return Err(EngineError::ToolFailed {
                tool: NAME.to_string(),
                message: format!(
                    "it cannot reach {}. In this version only Codex can.",
                    service.name
                ),
            });
        }
        // The role card goes in a file so no long text is passed as an
        // argument, which avoids quoting problems on Windows.
        let card_file = match &request.role_card {
            Some(card) => {
                let path = std::env::temp_dir().join(format!("{}.md", ids::new_id("aiorg-role")));
                std::fs::write(&path, card)?;
                Some(path)
            }
            None => None,
        };

        let args = arguments(request, card_file.as_deref());
        let outcome = process::run(
            &self.program,
            &args,
            Some(&request.workdir),
            &[],
            Some(&request.prompt),
            request.timeout,
        );
        if let Some(path) = &card_file {
            let _ = std::fs::remove_file(path);
        }

        let output = outcome?.ok_or_else(|| EngineError::Timeout {
            tool: NAME.to_string(),
            seconds: request.timeout.as_secs(),
        })?;

        // Claude Code prints run failures, such as a missing sign-in, as the
        // result on standard output, so try to read that first.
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

    /// `claude auth status` reports the sign-in. It ends with a failing
    /// exit code when signed out, and still prints its answer.
    fn discover(&self) -> Discovery {
        match report(&self.program, &["auth", "status"]) {
            Some(out) => parse_auth_status(&out.stdout),
            None => Discovery::failed(ToolId::ClaudeCode, "Claude Code did not answer".to_string()),
        }
    }
}

/// Reads what `claude auth status` prints: a JSON object saying whether
/// the tool is signed in and, when it is, with which kind of plan.
pub(crate) fn parse_auth_status(stdout: &str) -> Discovery {
    let mut found = Discovery::new(ToolId::ClaudeCode);
    // Claude Code has no command that lists its models or its limits.
    found.not_reported = vec![
        "its list of models (its help names short forms such as opus and sonnet)".to_string(),
        "how much of the plan is left".to_string(),
    ];
    match serde_json::from_str::<Value>(stdout.trim()) {
        Ok(status) => {
            found.signed_in = status.get("loggedIn").and_then(Value::as_bool);
            found.plan = status
                .get("subscriptionType")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .map(str::to_string);
            if found.signed_in.is_none() {
                found.problem = Some("Claude Code did not say whether it is signed in".to_string());
            }
        }
        Err(_) => {
            found.problem = Some("Claude Code did not report its sign-in status".to_string());
        }
    }
    found
}

/// The command-line arguments for one session.
pub(crate) fn arguments(request: &SessionRequest, role_card_file: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "-p".to_string(),
        "--output-format".to_string(),
        "json".to_string(),
    ];
    if let Some(model) = &request.model {
        args.push("--model".to_string());
        args.push(model.clone());
    }
    if let Some(file) = role_card_file {
        args.push("--append-system-prompt-file".to_string());
        args.push(file.display().to_string());
    }
    if request.write_access {
        args.push("--permission-mode".to_string());
        args.push("acceptEdits".to_string());
    }
    args
}

/// Reads the JSON that `claude -p --output-format json` prints.
pub(crate) fn parse(stdout: &str) -> Result<SessionResult> {
    let bad = |message: &str| EngineError::BadOutput {
        tool: NAME.to_string(),
        message: message.to_string(),
    };

    let value: Value = serde_json::from_str(stdout.trim()).map_err(|e| bad(&e.to_string()))?;

    // The result is normally one object. With verbose output it is a list
    // of messages whose last `result` entry is the one we want.
    let result = match &value {
        Value::Array(items) => items
            .iter()
            .rev()
            .find(|v| v.get("type").and_then(Value::as_str) == Some("result"))
            .ok_or_else(|| bad("no result message"))?,
        Value::Object(_) => &value,
        _ => return Err(bad("expected a JSON object")),
    };

    let text = result
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    if result.get("is_error").and_then(Value::as_bool) == Some(true) {
        return Err(EngineError::ToolFailed {
            tool: NAME.to_string(),
            message: if text.is_empty() {
                "the run ended with an error".to_string()
            } else {
                text
            },
        });
    }
    if result.get("result").is_none() {
        return Err(bad("the result has no text"));
    }

    let usage = result.get("usage");
    let count = |key: &str| -> u64 {
        usage
            .and_then(|u| u.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let cached = count("cache_read_input_tokens");

    Ok(SessionResult {
        text,
        session_id: result
            .get("session_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        model: result
            .get("modelUsage")
            .and_then(Value::as_object)
            .and_then(|m| m.keys().next().cloned()),
        usage: Usage {
            input_tokens: count("input_tokens") + count("cache_creation_input_tokens") + cached,
            output_tokens: count("output_tokens"),
            cached_input_tokens: cached,
        },
        cost_usd: result.get("total_cost_usd").and_then(Value::as_f64),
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
            workdir: PathBuf::from("."),
            model: model.map(str::to_string),
            write_access,
            service: None,
            timeout: Duration::from_secs(5),
        }
    }

    const SUCCESS: &str = r#"{
        "type": "result", "subtype": "success", "is_error": false,
        "duration_ms": 2140, "num_turns": 1,
        "result": "READY",
        "session_id": "0b6f4c0e-5c1c-4f6e-9a55-1d2f3e4a5b6c",
        "total_cost_usd": 0.0123,
        "usage": {
            "input_tokens": 12, "cache_creation_input_tokens": 300,
            "cache_read_input_tokens": 9000, "output_tokens": 4
        },
        "modelUsage": { "claude-example-model": { "inputTokens": 12 } }
    }"#;

    #[test]
    fn read_only_sessions_use_print_mode_with_json_output() {
        assert_eq!(
            arguments(&request(false, None), None),
            ["-p", "--output-format", "json"]
        );
    }

    #[test]
    fn model_role_card_and_write_access_add_their_flags() {
        let args = arguments(
            &request(true, Some("opus")),
            Some(Path::new("/tmp/card.md")),
        );
        assert_eq!(
            args,
            [
                "-p",
                "--output-format",
                "json",
                "--model",
                "opus",
                "--append-system-prompt-file",
                "/tmp/card.md",
                "--permission-mode",
                "acceptEdits"
            ]
        );
        assert!(!args.iter().any(|a| a == "--bare"));
    }

    #[test]
    fn parses_a_successful_result() {
        let r = parse(SUCCESS).unwrap();
        assert_eq!(r.text, "READY");
        assert_eq!(
            r.session_id.as_deref(),
            Some("0b6f4c0e-5c1c-4f6e-9a55-1d2f3e4a5b6c")
        );
        assert_eq!(r.model.as_deref(), Some("claude-example-model"));
        assert_eq!(r.usage.input_tokens, 9312);
        assert_eq!(r.usage.cached_input_tokens, 9000);
        assert_eq!(r.usage.output_tokens, 4);
        assert_eq!(r.cost_usd, Some(0.0123));
    }

    #[test]
    fn parses_a_list_of_messages() {
        let list = format!(r#"[{{"type":"system","subtype":"init"}},{SUCCESS}]"#);
        assert_eq!(parse(&list).unwrap().text, "READY");
    }

    #[test]
    fn reports_a_run_error_with_its_text() {
        let failed =
            r#"{"type":"result","is_error":true,"result":"Not signed in. Run claude to sign in."}"#;
        let err = parse(failed).unwrap_err().to_string();
        assert!(err.contains("Not signed in"), "{err}");
    }

    #[test]
    fn reads_the_sign_in_status() {
        // As `claude auth status` 2.1 prints it when signed out.
        let signed_out =
            r#"{ "loggedIn": false, "authMethod": "none", "apiProvider": "firstParty" }"#;
        let d = parse_auth_status(signed_out);
        assert_eq!(d.signed_in, Some(false));
        assert_eq!(d.plan, None);
        assert_eq!(d.not_reported.len(), 2);
        assert!(d.problem.is_none());

        let signed_in = r#"{ "loggedIn": true, "authMethod": "claude.ai", "email": "someone@example.com", "subscriptionType": "max" }"#;
        let d = parse_auth_status(signed_in);
        assert_eq!(d.signed_in, Some(true));
        assert_eq!(d.plan.as_deref(), Some("max"));
        assert!(
            !serde_json::to_string(&d)
                .unwrap()
                .contains("someone@example.com")
        );

        assert!(parse_auth_status("unknown command").problem.is_some());
    }

    #[test]
    fn rejects_output_that_is_not_json() {
        assert!(matches!(
            parse("command not found"),
            Err(EngineError::BadOutput { .. })
        ));
    }

    /// Writes a stand-in for the real program that runs `script`.
    #[cfg(unix)]
    fn stand_in(dir: &Path, script: &str) -> ClaudeCode {
        use std::os::unix::fs::PermissionsExt;
        let program = dir.join("claude");
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        ClaudeCode { program }
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_run_keeps_the_tools_own_explanation() {
        // What Claude Code 2.1 prints when it is not signed in: the reason
        // as the result, `is_error` set, and a failing exit code.
        let dir = tempfile::tempdir().unwrap();
        let tool = stand_in(
            dir.path(),
            r#"cat > /dev/null
printf '{"type":"result","subtype":"success","is_error":true,"result":"Authentication error","session_id":"s","usage":{"input_tokens":0,"output_tokens":0},"modelUsage":{}}'
exit 1"#,
        );
        let mut req = request(false, None);
        req.workdir = dir.path().to_path_buf();
        let err = tool.run(&req).unwrap_err();
        assert_eq!(err.to_string(), "Claude Code failed: Authentication error");
    }

    #[cfg(unix)]
    #[test]
    fn a_crash_without_json_reports_the_error_output() {
        let dir = tempfile::tempdir().unwrap();
        let tool = stand_in(
            dir.path(),
            "cat > /dev/null\necho 'unknown option --nope' >&2\nexit 2",
        );
        let mut req = request(false, None);
        req.workdir = dir.path().to_path_buf();
        let err = tool.run(&req).unwrap_err().to_string();
        assert!(err.contains("unknown option --nope"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_program_and_passes_the_prompt_on_stdin() {
        use std::os::unix::fs::PermissionsExt;

        // A stand-in for the real program: echoes the prompt back as JSON.
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("claude");
        std::fs::write(
            &fake,
            "#!/bin/sh\nprompt=$(cat)\nprintf '{\"type\":\"result\",\"is_error\":false,\"result\":\"got: %s\",\"session_id\":\"s1\"}' \"$prompt\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

        let tool = ClaudeCode { program: fake };
        let mut req = request(false, None);
        req.workdir = dir.path().to_path_buf();
        req.role_card = Some("Be brief.".into());
        let result = tool.run(&req).unwrap();
        assert_eq!(result.text, "got: hello");
        assert_eq!(result.session_id.as_deref(), Some("s1"));
    }
}
