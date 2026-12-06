//! Signing in to a tool.
//!
//! The app never signs anyone in and never sees a login. It opens a window
//! that runs the tool's own sign-in, and the customer completes it there
//! and in their browser, exactly as if they had started the tool
//! themselves.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::{Located, ToolId, find};
use crate::error::{EngineError, Result};

/// The arguments that start a tool's own sign-in.
pub fn sign_in_args(id: ToolId) -> &'static [&'static str] {
    match id {
        // `--claudeai` signs in with the Claude subscription, never with
        // an API account that bills per use.
        ToolId::ClaudeCode => &["auth", "login", "--claudeai"],
        ToolId::Codex => &["login"],
        // Antigravity has no sign-in command: it asks when it starts.
        ToolId::Antigravity => &[],
        // OpenCode has no account of its own.
        ToolId::OpenCode => &[],
    }
}

/// What the customer does in the window that opens.
pub fn sign_in_steps(id: ToolId) -> &'static str {
    match id {
        ToolId::ClaudeCode => {
            "A window opens and your browser shows Claude's sign-in. Approve it there, then press a key in the window to close it."
        }
        ToolId::Codex => {
            "A window opens and your browser shows ChatGPT's sign-in. Approve it there, then press a key in the window to close it."
        }
        ToolId::Antigravity => {
            "A window opens with Antigravity. Choose to sign in with Google, approve it in your browser, then close the window."
        }
        ToolId::OpenCode => "OpenCode needs no sign-in. Close the window.",
    }
}

/// The sign-in command as the customer would type it, for when the window
/// cannot be opened for them.
pub fn sign_in_command(id: ToolId, located: &Located) -> String {
    let program = match &located.found_in {
        // On the PATH, so its short name works in any terminal.
        None => id.command().to_string(),
        Some(_) => format!("\"{}\"", located.path.display()),
    };
    std::iter::once(program.as_str())
        .chain(sign_in_args(id).iter().copied())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A sign-in window that was opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignIn {
    pub tool: ToolId,
    /// What to do in the window, in words for the customer.
    pub steps: String,
}

/// Opens a window that runs the tool's own sign-in.
pub fn open_sign_in(id: ToolId) -> Result<SignIn> {
    let located = find(id).ok_or_else(|| EngineError::ToolMissing {
        tool: id.name().to_string(),
    })?;
    let by_hand = || {
        EngineError::Rule(format!(
            "the sign-in window could not be opened. Open a terminal yourself and run: {}",
            sign_in_command(id, &located)
        ))
    };

    let mut command = terminal_command(
        &format!("Sign in to {}", id.name()),
        &located.path,
        sign_in_args(id),
    )
    .ok_or_else(by_hand)?;
    command.spawn().map_err(|_| by_hand())?;

    Ok(SignIn {
        tool: id,
        steps: sign_in_steps(id).to_string(),
    })
}

#[cfg(any(windows, test))]
/// The command line for `cmd.exe` that shows a title, runs the program and
/// then waits for a key, so the customer can read how it ended. `None` if
/// the path holds a character `cmd.exe` would not take literally.
pub(crate) fn windows_command_line(title: &str, program: &Path, args: &[&str]) -> Option<String> {
    let program = program.to_str()?;
    if program.contains(['"', '%', '!']) {
        return None;
    }
    let mut run = format!("\"{program}\"");
    for arg in args {
        run.push(' ');
        run.push_str(arg);
    }
    // The outer quotes are removed by cmd.exe itself, which leaves the
    // quoted program path intact.
    Some(format!("/c \"title {title} & {run} & echo. & pause\""))
}

#[cfg(windows)]
fn terminal_command(title: &str, program: &Path, args: &[&str]) -> Option<Command> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut command = Command::new("cmd.exe");
    command
        .raw_arg(windows_command_line(title, program, args)?)
        .creation_flags(CREATE_NEW_CONSOLE);
    Some(command)
}

/// Terminal programs on Linux, each with the option that makes it run a
/// command, in the order they are tried.
#[cfg(not(windows))]
pub(crate) const LINUX_TERMINALS: [(&str, &[&str]); 7] = [
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("xterm", &["-e"]),
];

#[cfg(not(windows))]
fn terminal_command(_title: &str, program: &Path, args: &[&str]) -> Option<Command> {
    LINUX_TERMINALS.iter().find_map(|(terminal, option)| {
        let terminal = which::which(terminal).ok()?;
        let mut command = Command::new(terminal);
        command.args(*option).arg(program).args(args);
        Some(command)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn claude_code_signs_in_with_the_subscription() {
        let args = sign_in_args(ToolId::ClaudeCode);
        assert_eq!(args, ["auth", "login", "--claudeai"]);
        assert!(
            !args.contains(&"--console"),
            "never the pay-per-use account"
        );
    }

    #[test]
    fn the_command_to_type_uses_the_short_name_only_when_it_is_on_the_path() {
        let on_path = Located {
            path: PathBuf::from("/usr/local/bin/codex"),
            found_in: None,
        };
        assert_eq!(sign_in_command(ToolId::Codex, &on_path), "codex login");

        let elsewhere = Located {
            path: PathBuf::from("/home/me/.gemini/bin/agy"),
            found_in: Some("installed with Antigravity".into()),
        };
        assert_eq!(
            sign_in_command(ToolId::Antigravity, &elsewhere),
            "\"/home/me/.gemini/bin/agy\""
        );
    }

    #[test]
    fn the_windows_command_line_survives_spaces_in_the_path() {
        let line = windows_command_line(
            "Sign in to Claude Code",
            Path::new(r"C:\Users\A Person\.local\bin\claude.exe"),
            &["auth", "login", "--claudeai"],
        )
        .unwrap();
        assert_eq!(
            line,
            r#"/c "title Sign in to Claude Code & "C:\Users\A Person\.local\bin\claude.exe" auth login --claudeai & echo. & pause""#
        );
    }

    #[test]
    fn a_path_cmd_would_not_take_literally_is_refused() {
        for path in [r"C:\a%TEMP%\x.exe", "C:\\a\"b\\x.exe", r"C:\a!b\x.exe"] {
            assert_eq!(windows_command_line("t", Path::new(path), &[]), None);
        }
    }

    #[test]
    fn every_tool_says_what_to_do_in_its_window() {
        for id in ToolId::ALL {
            assert!(sign_in_steps(id).contains("window"));
        }
    }
}
