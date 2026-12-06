//! Runs a command-line tool the app knows only through a profile the
//! customer accepted (see `crate::profile`). Read-only sessions only, and
//! what the tool uses is not counted.

use super::{
    Connector, Discovery, SessionRequest, SessionResult, ToolId, Usage, failure_detail, process,
};
use crate::error::{EngineError, Result};
use crate::profile::PromptVia;

pub struct Other;

impl Connector for Other {
    fn tool(&self) -> ToolId {
        ToolId::Other
    }

    fn run(&self, request: &SessionRequest) -> Result<SessionResult> {
        let Some(profile) = &request.profile else {
            return Err(EngineError::Rule(
                "no tool was named. Choose one of the tools you added".into(),
            ));
        };
        let failed = |message: String| EngineError::ToolFailed {
            tool: profile.name.clone(),
            message,
        };
        if let Some(problem) = profile.problem() {
            return Err(failed(problem));
        }
        if request.write_access {
            return Err(failed(
                "it is known to OmniForge only through a profile, and such tools run read-only in this version".into(),
            ));
        }
        let mut program =
            process::find_command(&profile.command).ok_or_else(|| EngineError::ToolMissing {
                tool: profile.name.clone(),
            })?;

        let prompt = request.prompt_with_role_card();
        let (args, stdin) = match profile.prompt {
            PromptVia::Stdin => (
                profile.arguments(request.model.as_deref()),
                Some(prompt.as_str()),
            ),
            PromptVia::Argument => {
                // A batch file cannot take a long prompt as an argument, so
                // the program behind an npm launcher is started directly.
                let (direct, mut args) = process::direct_start(&program).ok_or_else(|| {
                    failed(
                        "it is started through a batch file, which cannot take a prompt as an argument. Install the tool's own program instead".into(),
                    )
                })?;
                program = direct;
                args.extend(profile.arguments_with_prompt(request.model.as_deref(), &prompt));
                (args, None)
            }
        };
        let output = process::run(
            &program,
            &args,
            Some(&request.workdir),
            &[],
            stdin,
            request.timeout,
        )?
        .ok_or_else(|| EngineError::Timeout {
            tool: profile.name.clone(),
            seconds: request.timeout.as_secs(),
        })?;

        match profile.answer(&output.stdout) {
            Some(text) if output.success() => Ok(SessionResult {
                text: text.trim().to_string(),
                session_id: None,
                model: request.model.clone(),
                usage: Usage::default(),
                cost_usd: None,
            }),
            _ if !output.success() => Err(failed(failure_detail(&output))),
            _ => Err(EngineError::BadOutput {
                tool: profile.name.clone(),
                message: "it ran but the answer was not where the profile says it is".to_string(),
            }),
        }
    }

    /// A profile tool reports nothing about itself.
    fn discover(&self) -> Discovery {
        Discovery::new(ToolId::Other)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    use super::*;
    use crate::profile::{Output, Profile};

    /// A small program standing in for someone's AI tool.
    fn tool(dir: &std::path::Path, script: &str) -> Profile {
        let path = dir.join("mytool");
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        Profile {
            id: "mytool".into(),
            name: "My Tool".into(),
            command: path.display().to_string(),
            args: vec!["ask".into(), "--json".into()],
            model_args: vec!["--model".into(), "{model}".into()],
            prompt: PromptVia::Stdin,
            output: Output::Json {
                answer: "reply".into(),
            },
            models: vec![],
        }
    }

    fn request(profile: Profile, model: Option<&str>) -> SessionRequest {
        SessionRequest {
            prompt: "say READY".into(),
            role_card: None,
            workdir: std::env::temp_dir(),
            model: model.map(str::to_string),
            write_access: false,
            network: false,
            service: None,
            profile: Some(profile),
            timeout: Duration::from_secs(20),
        }
    }

    #[test]
    fn runs_the_tool_as_its_profile_says_and_reads_the_answer() {
        let dir = tempfile::tempdir().unwrap();
        // Echoes its arguments and what came in on standard input.
        let profile = tool(
            dir.path(),
            r#"read prompt; printf '{"reply": "%s | %s"}' "$*" "$prompt""#,
        );
        let result = Other.run(&request(profile.clone(), Some("big"))).unwrap();
        assert_eq!(result.text, "ask --json --model big | say READY");
        assert_eq!(result.usage, Usage::default());

        let mut as_argument = profile;
        as_argument.prompt = PromptVia::Argument;
        let result = Other.run(&request(as_argument, None)).unwrap();
        assert_eq!(result.text, "ask --json say READY |");
    }

    #[test]
    fn failures_are_told_in_the_tools_name() {
        let dir = tempfile::tempdir().unwrap();
        let failing = tool(dir.path(), "echo 'not signed in' >&2; exit 3");
        let message = Other.run(&request(failing, None)).unwrap_err().to_string();
        assert!(
            message.contains("My Tool") && message.contains("not signed in"),
            "{message}"
        );

        let silent = tool(dir.path(), r#"printf '{"other": 1}'"#);
        let message = Other.run(&request(silent, None)).unwrap_err().to_string();
        assert!(message.contains("not where the profile says"), "{message}");

        let mut writing = request(tool(dir.path(), "true"), None);
        writing.write_access = true;
        assert!(
            Other
                .run(&writing)
                .unwrap_err()
                .to_string()
                .contains("read-only")
        );

        let mut unsafe_profile = tool(dir.path(), "true");
        unsafe_profile
            .args
            .push("--dangerously-skip-permissions".into());
        let message = Other
            .run(&request(unsafe_profile, None))
            .unwrap_err()
            .to_string();
        assert!(message.contains("safety checks"), "{message}");
    }
}
