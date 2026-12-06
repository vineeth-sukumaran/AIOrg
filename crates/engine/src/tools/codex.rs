//! Connector for Codex, OpenAI's command-line tool.
//!
//! Uses the documented non-interactive mode: `codex exec --json`, which
//! prints one JSON event per line. The prompt goes on standard input.
//! Reference: https://learn.chatgpt.com/docs/non-interactive-mode
//! Checked against codex-cli 0.155 (`exec --help`) and 0.167 (a real run).
//!
//! `codex exec` reuses the sign-in the customer already saved.

use std::path::PathBuf;

use std::time::Duration;

use serde_json::Value;

use super::discovery::window_name;
use super::{
    Connector, Discovery, Limit, ModelInfo, SessionRequest, SessionResult, ToolId, Usage,
    failure_detail, locate, process,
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

    /// Asks `codex app-server`, the interface Codex's own apps use, about
    /// the account, its limits and its models.
    fn discover(&self) -> Discovery {
        let all_answered = |so_far: &str| answers(so_far).iter().all(Option::is_some);
        match process::exchange(
            &self.program,
            &["app-server".to_string()],
            None,
            DISCOVERY_REQUESTS,
            all_answered,
            Duration::from_secs(40),
        ) {
            Ok(stdout) => parse_discovery(&stdout),
            Err(e) => Discovery::failed(ToolId::Codex, format!("Codex could not be started: {e}")),
        }
    }
}

/// What is sent to `codex app-server` to ask about the account, its limits
/// and its models. One JSON message per line.
const DISCOVERY_REQUESTS: &str = concat!(
    r#"{"method":"initialize","id":0,"params":{"clientInfo":{"name":"omniforge","title":"OmniForge","version":"0.1.0"}}}"#,
    "\n",
    r#"{"method":"initialized"}"#,
    "\n",
    r#"{"method":"account/read","id":1,"params":{"refreshToken":false}}"#,
    "\n",
    r#"{"method":"account/rateLimits/read","id":2}"#,
    "\n",
    r#"{"method":"model/list","id":3,"params":{}}"#,
    "\n",
);

/// The answers to the three questions in `DISCOVERY_REQUESTS`, by number.
fn answers(stdout: &str) -> [Option<Value>; 3] {
    let mut found = [None, None, None];
    for line in stdout.lines() {
        let Ok(message) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if let Some(n @ 1..=3) = message.get("id").and_then(Value::as_u64) {
            found[n as usize - 1] = Some(message);
        }
    }
    found
}

/// Reads the answers of `codex app-server` into what the app shows. The
/// account's e-mail address and ids are in the answers and are left there.
pub(crate) fn parse_discovery(stdout: &str) -> Discovery {
    let mut found = Discovery::new(ToolId::Codex);
    let [account, limits, models] = answers(stdout);
    let result = |m: &Option<Value>| m.as_ref().and_then(|m| m.get("result")).cloned();
    let refused = |m: &Option<Value>| {
        m.as_ref()
            .and_then(|m| m.get("error"))
            .and_then(|e| e.get("message"))
            .and_then(Value::as_str)
            .map(str::to_string)
    };

    match result(&account) {
        Some(r) => {
            let signed_in = r.get("account").is_some_and(|a| !a.is_null());
            found.signed_in = Some(signed_in);
            found.plan = r
                .get("account")
                .and_then(|a| a.get("planType"))
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        None => found.problem = refused(&account),
    }

    if let Some(r) = result(&limits) {
        let rate = r.get("rateLimits");
        for window in ["primary", "secondary"] {
            let Some(w) = rate.and_then(|x| x.get(window)).filter(|w| !w.is_null()) else {
                continue;
            };
            let used = w.get("usedPercent").and_then(Value::as_f64);
            found.limits.push(Limit {
                name: w
                    .get("windowDurationMins")
                    .and_then(Value::as_u64)
                    .map(window_name)
                    .unwrap_or_else(|| "Limit".to_string()),
                remaining_percent: used.map(|u| (100.0 - u).clamp(0.0, 100.0)),
                resets_at: w.get("resetsAt").and_then(Value::as_u64),
            });
        }
        let credits = rate.and_then(|x| x.get("credits"));
        if credits
            .and_then(|c| c.get("hasCredits"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            found.credits = credits
                .and_then(|c| c.get("balance"))
                .and_then(|b| b.as_str().and_then(|s| s.parse().ok()).or(b.as_f64()));
        }
    }
    if found.limits.is_empty() {
        found
            .not_reported
            .push("how much of the plan is left".to_string());
    }

    if let Some(list) = result(&models)
        .as_ref()
        .and_then(|r| r.get("data"))
        .and_then(Value::as_array)
    {
        found.models = list
            .iter()
            .filter(|m| m.get("hidden").and_then(Value::as_bool) != Some(true))
            .filter_map(|m| {
                let id = m.get("id").and_then(Value::as_str)?;
                let text = |key: &str| m.get(key).and_then(Value::as_str).map(str::to_string);
                Some(ModelInfo {
                    id: id.to_string(),
                    name: text("displayName").unwrap_or_else(|| id.to_string()),
                    description: text("description"),
                    is_default: m.get("isDefault").and_then(Value::as_bool) == Some(true),
                })
            })
            .collect();
    }
    if found.models.is_empty() {
        found.not_reported.push("its list of models".to_string());
    }

    if account.is_none() && limits.is_none() && models.is_none() {
        found.problem = Some("Codex did not answer questions about the account".to_string());
    }
    found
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
    if let Some(service) = &request.service {
        // The service is described for this one session only. The
        // customer's own Codex settings are not touched, and the key is
        // read by Codex from the variable named here.
        let quoted = |text: &str| serde_json::Value::from(text).to_string();
        let mut set = |key: &str, value: String| {
            args.push("-c".to_string());
            args.push(format!("{key}={value}"));
        };
        let table = format!("model_providers.{}", service.id);
        set("model_provider", quoted(&service.id));
        set(&format!("{table}.name"), quoted(&service.name));
        set(&format!("{table}.base_url"), quoted(&service.base_url));
        if let Some(variable) = &service.key_variable {
            set(&format!("{table}.env_key"), quoted(variable));
        }
    }
    if request.write_access {
        args.push("--sandbox".to_string());
        args.push("workspace-write".to_string());
        if request.network {
            // The sandbox keeps commands off the network unless this is
            // set. For this one session only (OpenAI's page on approvals
            // and security, read on 6 December 2026).
            args.push("-c".to_string());
            args.push("sandbox_workspace_write.network_access=true".to_string());
        }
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
            network: false,
            service: None,
            profile: None,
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
    fn a_service_is_described_for_the_one_session() {
        let mut request = request(false, Some("maker/big"));
        request.service = Some(crate::tools::ServiceAccess {
            id: "router".into(),
            name: "Open \"Router\"".into(),
            base_url: "https://router.example/api/v1".into(),
            key_variable: Some("ROUTER_KEY".into()),
        });
        let args = arguments(&request);
        let settings: Vec<&str> = args
            .iter()
            .zip(args.iter().skip(1))
            .filter(|(flag, _)| *flag == "-c")
            .map(|(_, value)| value.as_str())
            .collect();
        assert_eq!(
            settings,
            [
                "model_provider=\"router\"",
                "model_providers.router.name=\"Open \\\"Router\\\"\"",
                "model_providers.router.base_url=\"https://router.example/api/v1\"",
                "model_providers.router.env_key=\"ROUTER_KEY\"",
            ]
        );
        // A model server on the PC needs no key.
        request.service.as_mut().unwrap().key_variable = None;
        assert!(!arguments(&request).join(" ").contains("env_key"));
    }

    #[test]
    fn read_only_sessions_keep_the_default_sandbox() {
        assert_eq!(
            arguments(&request(false, None)),
            ["exec", "--json", "--skip-git-repo-check", "-C", "/work"]
        );
    }

    #[test]
    fn the_network_is_opened_only_for_a_write_session_that_was_given_it() {
        let mut writing = request(true, None);
        assert!(
            !arguments(&writing)
                .iter()
                .any(|a| a.contains("network_access"))
        );
        writing.network = true;
        let args = arguments(&writing);
        let at = args.iter().position(|a| a == "workspace-write").unwrap();
        assert_eq!(
            args[at + 1..],
            ["-c", "sandbox_workspace_write.network_access=true"]
        );
        // A session that may not write never gets the network either.
        let mut reading = request(false, None);
        reading.network = true;
        assert!(
            !arguments(&reading)
                .iter()
                .any(|a| a.contains("network_access"))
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

    // As `codex app-server` 0.167 answers, shortened. The e-mail address
    // and ids in the real answers are not read.
    const APP_SERVER: &str = r#"{"id":0,"result":{"userAgent":"omniforge/0.167.0","platformOs":"windows"}}
{"method":"configWarning","params":{"summary":"ignored setting"}}
{"id":3,"result":{"data":[{"id":"gpt-example-fast","displayName":"GPT Example Fast","description":"Fast, go-to model.","hidden":false,"isDefault":true},{"id":"gpt-example-deep","displayName":"GPT Example Deep","description":"Most capable.","hidden":false,"isDefault":false},{"id":"internal-review","displayName":"Internal","hidden":true,"isDefault":false}]}}
{"id":1,"result":{"account":{"type":"chatgpt","email":"someone@example.com","planType":"prolite"},"requiresOpenaiAuth":true}}
{"id":2,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":8,"windowDurationMins":10080,"resetsAt":1797070192},"secondary":null,"credits":{"hasCredits":true,"unlimited":false,"balance":"75000.0000000000"},"planType":"prolite"}}}"#;

    #[test]
    fn reads_plan_limits_credits_and_models_from_the_app_server() {
        let d = parse_discovery(APP_SERVER);
        assert_eq!(d.signed_in, Some(true));
        assert_eq!(d.plan.as_deref(), Some("prolite"));
        assert_eq!(d.credits, Some(75000.0));
        assert_eq!(d.limits.len(), 1);
        assert_eq!(d.limits[0].name, "Weekly");
        assert_eq!(d.limits[0].remaining_percent, Some(92.0));
        assert_eq!(d.limits[0].resets_at, Some(1797070192));
        assert_eq!(d.models.len(), 2, "hidden models are left out");
        assert!(d.models[0].is_default);
        assert_eq!(d.models[1].name, "GPT Example Deep");
        assert!(d.not_reported.is_empty());
        assert!(d.problem.is_none());
        let saved = serde_json::to_string(&d).unwrap();
        assert!(
            !saved.contains("someone@example.com"),
            "the address is not kept"
        );
    }

    #[test]
    fn a_signed_out_or_silent_codex_is_reported_as_such() {
        let signed_out = r#"{"id":1,"result":{"account":null,"requiresOpenaiAuth":true}}
{"id":2,"error":{"code":-32600,"message":"authentication required"}}
{"id":3,"result":{"data":[]}}"#;
        let d = parse_discovery(signed_out);
        assert_eq!(d.signed_in, Some(false));
        assert!(d.limits.is_empty());
        assert_eq!(d.not_reported.len(), 2);

        let silent = parse_discovery("");
        assert!(silent.problem.is_some());
        assert_eq!(silent.signed_in, None);
    }

    #[test]
    fn the_questions_are_one_json_message_per_line() {
        let lines: Vec<&str> = DISCOVERY_REQUESTS.lines().collect();
        assert_eq!(lines.len(), 5);
        for line in lines {
            serde_json::from_str::<Value>(line).unwrap();
        }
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
