//! Connector for OpenCode (`opencode`), an open-source agent that talks to
//! many model services.
//!
//! OpenCode has no subscription of its own that the app uses. The app runs
//! it only to reach a service the customer added (one billed per use, a
//! gateway, a model server on the PC), as a second way besides Codex, so
//! that such services do not depend on one tool.
//!
//! Uses `opencode run --format json`, with the prompt on standard input.
//! The service is described for the one session through the environment
//! variable `OPENCODE_CONFIG_CONTENT`; the customer's own OpenCode settings
//! are not touched, and OpenCode reads the key from the variable named
//! there. Checked against OpenCode 1.19.6 with a stand-in service.
//! Reference: https://opencode.ai/docs

use std::path::PathBuf;

use serde_json::{Value, json};

use super::{
    Connector, Discovery, ServiceAccess, SessionRequest, SessionResult, ToolId, Usage,
    failure_detail, locate, process,
};
use crate::error::{EngineError, Result};

const NAME: &str = "OpenCode";

pub struct OpenCode {
    pub program: PathBuf,
}

impl OpenCode {
    pub fn locate() -> Result<Self> {
        Ok(OpenCode {
            program: locate(ToolId::OpenCode)?,
        })
    }
}

impl Connector for OpenCode {
    fn tool(&self) -> ToolId {
        ToolId::OpenCode
    }

    fn run(&self, request: &SessionRequest) -> Result<SessionResult> {
        let (Some(service), Some(model)) = (&request.service, &request.model) else {
            return Err(EngineError::ToolFailed {
                tool: NAME.to_string(),
                message:
                    "it is used to reach the services you added. Choose a model of one of them."
                        .to_string(),
            });
        };
        let settings = settings(service, model, request.write_access);
        let output = process::run(
            &self.program,
            &arguments(request, service, model),
            Some(&request.workdir),
            &[("OPENCODE_CONFIG_CONTENT", &settings)],
            Some(&request.prompt_with_role_card()),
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

    /// OpenCode has no plan, sign-in or limits of its own to report.
    fn discover(&self) -> Discovery {
        let mut found = Discovery::new(ToolId::OpenCode);
        found.not_reported.push(
            "a plan or limits: it has none of its own and reaches the services you add".to_string(),
        );
        found
    }
}

pub(crate) fn arguments(
    request: &SessionRequest,
    service: &ServiceAccess,
    model: &str,
) -> Vec<String> {
    vec![
        "run".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "--model".to_string(),
        format!("{}/{model}", service.id),
        "--dir".to_string(),
        request.workdir.display().to_string(),
    ]
}

/// The settings for one session: where the service is, which variable
/// holds its key, and what the session may do. No key is in here.
pub(crate) fn settings(service: &ServiceAccess, model: &str, write_access: bool) -> String {
    let mut options = json!({ "baseURL": service.base_url });
    if let Some(variable) = &service.key_variable {
        options["apiKey"] = json!(format!("{{env:{variable}}}"));
    }
    json!({
        "provider": {
            service.id.as_str(): {
                "npm": "@ai-sdk/openai-compatible",
                "name": service.name,
                "options": options,
                "models": { model: { "name": model } },
            }
        },
        // OpenCode has no sandbox, so commands stay off; files may change
        // only in a session that is allowed to write.
        "permission": {
            "edit": if write_access { "allow" } else { "deny" },
            "bash": "deny",
        },
    })
    .to_string()
}

/// Reads the JSON Lines that `opencode run --format json` prints. The
/// answer is the text of the last step that wrote any.
pub(crate) fn parse(stdout: &str) -> Result<SessionResult> {
    let mut step_text = String::new();
    let mut answer: Option<String> = None;
    let mut usage = Usage::default();
    let mut cost = 0.0;
    let mut session_id = None;
    let mut seen = false;

    for line in stdout.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        seen = true;
        if session_id.is_none() {
            session_id = event
                .get("sessionID")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        let part = &event["part"];
        match event.get("type").and_then(Value::as_str) {
            Some("step_start") => step_text.clear(),
            Some("text") => step_text.push_str(part["text"].as_str().unwrap_or_default()),
            Some("step_finish") => {
                if !step_text.trim().is_empty() {
                    answer = Some(std::mem::take(&mut step_text));
                }
                let tokens = &part["tokens"];
                let count = |v: &Value| v.as_u64().unwrap_or(0);
                let cached = count(&tokens["cache"]["read"]);
                usage.input_tokens += count(&tokens["input"]) + cached;
                usage.cached_input_tokens += cached;
                usage.output_tokens += count(&tokens["output"]) + count(&tokens["reasoning"]);
                cost += part["cost"].as_f64().unwrap_or(0.0);
            }
            Some("error") => {
                let data = &event["error"]["data"];
                let said = data["message"]
                    .as_str()
                    .or_else(|| event["error"]["name"].as_str())
                    .unwrap_or("it reported an error without saying which");
                let message = match data["statusCode"].as_u64() {
                    Some(401 | 403) => format!(
                        "the service did not accept the key ({said}). Check the key in its variable"
                    ),
                    Some(code) => format!("the service answered with error {code}: {said}"),
                    None => said.to_string(),
                };
                return Err(EngineError::ToolFailed {
                    tool: NAME.to_string(),
                    message,
                });
            }
            _ => {}
        }
    }
    if !step_text.trim().is_empty() {
        answer = Some(step_text);
    }

    match answer {
        Some(text) => Ok(SessionResult {
            text: text.trim().to_string(),
            session_id,
            model: None,
            usage,
            cost_usd: (cost > 0.0).then_some(cost),
        }),
        None => Err(EngineError::BadOutput {
            tool: NAME.to_string(),
            message: if seen {
                "the run ended without an answer".to_string()
            } else {
                "it printed nothing that could be read".to_string()
            },
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn service(key_variable: Option<&str>) -> ServiceAccess {
        ServiceAccess {
            id: "router".into(),
            name: "Open Router".into(),
            base_url: "https://router.example/api/v1".into(),
            key_variable: key_variable.map(str::to_string),
        }
    }

    fn request(write_access: bool) -> SessionRequest {
        SessionRequest {
            prompt: "hello".into(),
            role_card: None,
            workdir: PathBuf::from("work"),
            model: Some("maker/big".into()),
            write_access,
            network: false,
            service: Some(service(Some("ROUTER_KEY"))),
            profile: None,
            timeout: Duration::from_secs(1),
        }
    }

    #[test]
    fn the_model_is_named_with_its_service() {
        let r = request(false);
        assert_eq!(
            arguments(&r, r.service.as_ref().unwrap(), "maker/big"),
            [
                "run",
                "--format",
                "json",
                "--model",
                "router/maker/big",
                "--dir",
                "work"
            ]
        );
    }

    #[test]
    fn the_settings_name_the_key_variable_and_hold_no_key() {
        let made: Value =
            serde_json::from_str(&settings(&service(Some("ROUTER_KEY")), "maker/big", false))
                .unwrap();
        let provider = &made["provider"]["router"];
        assert_eq!(
            provider["options"]["baseURL"],
            "https://router.example/api/v1"
        );
        assert_eq!(provider["options"]["apiKey"], "{env:ROUTER_KEY}");
        assert_eq!(provider["models"]["maker/big"]["name"], "maker/big");
        assert_eq!(made["permission"]["edit"], "deny");
        assert_eq!(made["permission"]["bash"], "deny");

        // A model server on the PC needs no key; a writing session may edit.
        let local: Value = serde_json::from_str(&settings(&service(None), "m", true)).unwrap();
        assert!(
            local["provider"]["router"]["options"]
                .get("apiKey")
                .is_none()
        );
        assert_eq!(local["permission"]["edit"], "allow");
        assert_eq!(local["permission"]["bash"], "deny");
    }

    // As printed by OpenCode 1.19.6 against a stand-in service.
    const RUN: &str = r#"{"type":"step_start","timestamp":1,"sessionID":"ses_1","part":{"type":"step-start"}}
{"type":"text","timestamp":1,"sessionID":"ses_1","part":{"type":"text","text":"Let me look."}}
{"type":"step_finish","timestamp":1,"sessionID":"ses_1","part":{"reason":"tool-calls","type":"step-finish","tokens":{"total":1100,"input":1000,"output":40,"reasoning":10,"cache":{"write":0,"read":50}},"cost":0.002}}
{"type":"step_start","timestamp":2,"sessionID":"ses_1","part":{"type":"step-start"}}
{"type":"text","timestamp":2,"sessionID":"ses_1","part":{"type":"text","text":"READY"}}
{"type":"step_finish","timestamp":2,"sessionID":"ses_1","part":{"reason":"stop","type":"step-finish","tokens":{"total":1239,"input":1234,"output":5,"reasoning":0,"cache":{"write":0,"read":0}},"cost":0.001}}
"#;

    #[test]
    fn reads_the_answer_of_the_last_step_and_adds_up_what_was_used() {
        let result = parse(RUN).unwrap();
        assert_eq!(result.text, "READY");
        assert_eq!(result.session_id.as_deref(), Some("ses_1"));
        assert_eq!(result.usage.input_tokens, 2284);
        assert_eq!(result.usage.cached_input_tokens, 50);
        assert_eq!(result.usage.output_tokens, 55);
        assert!((result.cost_usd.unwrap() - 0.003).abs() < 1e-9);
    }

    #[test]
    fn a_refused_key_is_said_in_plain_words() {
        let out = r#"{"type":"error","timestamp":1,"sessionID":"ses_1","error":{"name":"APIError","data":{"message":"wrong key","statusCode":401,"isRetryable":false}}}"#;
        let message = parse(out).unwrap_err().to_string();
        assert!(
            message.contains("did not accept the key (wrong key)"),
            "{message}"
        );

        let other = r#"{"type":"error","error":{"name":"UnknownError","data":{"message":"Unexpected server error."}}}"#;
        assert!(
            parse(other)
                .unwrap_err()
                .to_string()
                .contains("Unexpected server error.")
        );
    }

    #[test]
    fn output_without_an_answer_is_rejected() {
        assert!(parse("").is_err());
        assert!(parse(r#"{"type":"step_start","part":{}}"#).is_err());
    }

    #[test]
    fn it_does_nothing_without_a_service() {
        let mut r = request(false);
        r.service = None;
        let tool = OpenCode {
            program: PathBuf::from("opencode"),
        };
        let message = tool.run(&r).unwrap_err().to_string();
        assert!(
            message.contains("reach the services you added"),
            "{message}"
        );
    }
}
