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
        service: None,
        timeout: Duration::from_secs(180),
    };
    let result = connector(tool).unwrap().run(&request).unwrap();
    println!("{result:#?}");
    assert!(result.text.to_uppercase().contains("READY"));
    assert!(result.session_id.is_some(), "the tool reported no session");
    assert!(result.usage.output_tokens > 0, "the tool reported no usage");
}

/// Asks each installed tool about itself. Uses none of your plans.
#[test]
#[ignore = "asks the tools on this PC about your accounts"]
fn real_tools_report_about_themselves() {
    for tool in ToolId::ALL {
        if !detect(tool).installed {
            println!("{tool:?}: not installed");
            continue;
        }
        let found = connector(tool).unwrap().discover();
        println!(
            "{tool:?}: signed_in={:?} plan={:?} credits={:?} models={} limits={:?} not_reported={:?} problem={:?}",
            found.signed_in,
            found.plan,
            found.credits,
            found.models.len(),
            found.limits,
            found.not_reported,
            found.problem
        );
        for model in found.models.iter().take(4) {
            println!(
                "    {} | {} | default={}",
                model.id, model.name, model.is_default
            );
        }
    }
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
