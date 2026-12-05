//! Checks against the real vendor tools installed and signed in on this PC.
//!
//! These use a little of your subscription, so they do not run by default:
//!
//! ```sh
//! cargo test -p aiorg-engine --test real_tools -- --ignored --nocapture
//! ```
//!
//! Run them after a vendor tool updates, to catch changes in its options or
//! its output before customers do.

use std::time::Duration;

use aiorg_engine::tools::{SessionRequest, ToolId, connector, detect};

fn probe(tool: ToolId) {
    let info = detect(tool);
    println!("{}: {:?} {:?}", info.name, info.path, info.version);
    assert!(info.installed, "{} is not installed on this PC", info.name);

    let workdir = tempfile::tempdir().unwrap();
    let request = SessionRequest {
        prompt: "Reply with the single word READY and nothing else.".to_string(),
        role_card: Some("You answer in one word.".to_string()),
        workdir: workdir.path().to_path_buf(),
        model: None,
        write_access: false,
        timeout: Duration::from_secs(180),
    };
    let result = connector(tool).unwrap().run(&request).unwrap();
    println!("{result:#?}");
    assert!(result.text.to_uppercase().contains("READY"));
    assert!(result.session_id.is_some(), "the tool reported no session");
    assert!(result.usage.output_tokens > 0, "the tool reported no usage");
}

#[test]
#[ignore = "uses your Claude subscription"]
fn real_claude_code_answers() {
    probe(ToolId::ClaudeCode);
}

#[test]
#[ignore = "uses your ChatGPT subscription"]
fn real_codex_answers() {
    probe(ToolId::Codex);
}

#[test]
#[ignore = "uses your Google subscription"]
fn real_antigravity_answers() {
    probe(ToolId::Antigravity);
}
