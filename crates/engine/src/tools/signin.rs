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
        ToolId::OpenCode | ToolId::Other => &[],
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
        ToolId::Other => "Sign in with the tool's own command.",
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

/// The npm package that installs a tool, by its maker's documentation,
/// read on 6 December 2026. Antigravity has no such package.
fn npm_package(id: ToolId) -> Option<&'static str> {
    match id {
        ToolId::ClaudeCode => Some("@anthropic-ai/claude-code"),
        ToolId::Codex => Some("@openai/codex"),
        ToolId::OpenCode => Some("opencode-ai"),
        ToolId::Antigravity | ToolId::Other => None,
    }
}

/// The maker's own page on installing the tool.
pub fn install_page(id: ToolId) -> &'static str {
    match id {
        ToolId::ClaudeCode => "https://code.claude.com/docs/en/setup",
        ToolId::Codex => "https://developers.openai.com/codex",
        ToolId::Antigravity => "https://antigravity.google/download",
        ToolId::OpenCode => "https://opencode.ai/docs",
        ToolId::Other => "",
    }
}

/// The command that installs the tool, if this PC has what it needs
/// (npm). Shown to the customer before it is run.
pub fn install_command(id: ToolId) -> Option<String> {
    let package = npm_package(id)?;
    which::which("npm").ok()?;
    Some(format!("npm install -g {package}"))
}

/// The arguments of a tool's own update command, where it has one.
/// Claude Code's help lists `update`, and its own message about a model it
/// is too old for says to run it (seen with 2.1.104 on 6 December 2026).
pub fn update_args(id: ToolId) -> Option<&'static [&'static str]> {
    match id {
        ToolId::ClaudeCode => Some(&["update"]),
        ToolId::Codex | ToolId::Antigravity | ToolId::OpenCode | ToolId::Other => None,
    }
}

/// Opens a window that runs the tool's own update, so the customer sees
/// what happens.
pub fn open_update(id: ToolId) -> Result<Opened> {
    let args = update_args(id).ok_or_else(|| {
        EngineError::Rule(format!(
            "{} has no update command the app can run. Update it the way you installed it",
            id.name()
        ))
    })?;
    let located = find(id).ok_or_else(|| EngineError::ToolMissing {
        tool: id.name().to_string(),
    })?;
    let by_hand = || {
        EngineError::Rule(format!(
            "the update window could not be opened. Open a terminal yourself and run: {} {}",
            id.command(),
            args.join(" ")
        ))
    };
    let mut command = terminal_command(&format!("Update {}", id.name()), &located.path, args)
        .ok_or_else(by_hand)?;
    command.spawn().map_err(|_| by_hand())?;
    Ok(Opened {
        steps: format!(
            "A window opens and {} updates itself. When it has finished, press a key in the window to close it.",
            id.name()
        ),
    })
}

/// A window that was opened for the customer, with what to do in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    pub steps: String,
}

/// Opens a window that runs the maker's install command, so the customer
/// sees what happens and can answer anything it asks.
pub fn open_install(id: ToolId) -> Result<Opened> {
    let package = npm_package(id).ok_or_else(|| {
        EngineError::Rule(format!(
            "{} has no install command the app can run. Use its download page",
            id.name()
        ))
    })?;
    let npm = which::which("npm").map_err(|_| {
        EngineError::Rule(format!(
            "npm is not on this PC, so {} cannot be installed from here. Use its download page",
            id.name()
        ))
    })?;
    let by_hand = || {
        EngineError::Rule(format!(
            "the install window could not be opened. Open a terminal yourself and run: npm install -g {package}"
        ))
    };
    let mut command = terminal_command(
        &format!("Install {}", id.name()),
        &npm,
        &["install", "-g", package],
    )
    .ok_or_else(by_hand)?;
    command.spawn().map_err(|_| by_hand())?;
    Ok(Opened {
        steps: format!(
            "A window opens and installs {}. When it has finished, close it and choose Look again.",
            id.name()
        ),
    })
}

/// Where the key for a service is, as far as the app may know: only
/// whether it exists, never what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyState {
    /// The variable is set for this app, so a tool it starts can read it.
    pub in_app: bool,
    /// The variable is saved for the customer's account on this PC. When
    /// it is saved but not yet set for the app, the app has to be reopened.
    pub saved: bool,
}

fn is_variable_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether the variable that holds a service's key exists. The value is
/// never read: on Windows the system is asked for a yes or no.
pub fn key_state(variable: &str) -> KeyState {
    let variable = variable.trim();
    let in_app = std::env::var_os(variable).is_some();
    let saved = in_app || (is_variable_name(variable) && saved_for_account(variable));
    KeyState { in_app, saved }
}

#[cfg(windows)]
fn saved_for_account(variable: &str) -> bool {
    let script = format!("[bool][Environment]::GetEnvironmentVariable('{variable}','User')");
    which::which("powershell")
        .ok()
        .and_then(|powershell| {
            super::process::run(
                &powershell,
                &["-NoProfile".to_string(), "-Command".to_string(), script],
                None,
                &[],
                None,
                std::time::Duration::from_secs(20),
            )
            .ok()?
        })
        .is_some_and(|out| out.stdout.trim().eq_ignore_ascii_case("true"))
}

#[cfg(not(windows))]
fn saved_for_account(_variable: &str) -> bool {
    // There is no one place on Linux where an account's variables are kept.
    false
}

#[cfg(any(windows, test))]
/// The PowerShell that asks for a key without showing it and saves it in
/// the customer's Windows account. The key goes from the customer to
/// Windows; the app is not in between.
pub(crate) fn key_entry_script(variable: &str, service: &str) -> String {
    let service: String = service
        .chars()
        .filter(|c| c.is_alphanumeric() || " .-_".contains(*c))
        .collect();
    format!(
        "Write-Host 'Paste the key for {service} and press Enter. It is not shown while you type.'\r\n\
         $secure = Read-Host -AsSecureString\r\n\
         $plain = [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))\r\n\
         if ($plain) {{ [Environment]::SetEnvironmentVariable('{variable}', $plain, 'User'); Write-Host 'Saved for your Windows account. Close OmniForge and open it again so it can be used.' }} else {{ Write-Host 'Nothing was entered, so nothing was saved.' }}\r\n"
    )
}

/// Opens a window that asks for a service's key and saves it under the
/// variable's name in the customer's account.
pub fn open_key_entry(variable: &str, service: &str) -> Result<Opened> {
    let variable = variable.trim();
    if !is_variable_name(variable) {
        return Err(EngineError::Rule(
            "the variable for the key may hold letters, digits and _ only".into(),
        ));
    }
    open_key_window(variable, service)
}

#[cfg(windows)]
fn open_key_window(variable: &str, service: &str) -> Result<Opened> {
    use base64::Engine as _;
    let by_hand = || {
        EngineError::Rule(format!(
            "the window for the key could not be opened. Open a terminal yourself and run: setx {variable} \"your key\""
        ))
    };
    let powershell = which::which("powershell").map_err(|_| by_hand())?;
    // PowerShell takes a whole script as base64 of its UTF-16 text, which
    // needs no quoting on the way through cmd.exe.
    let utf16: Vec<u8> = key_entry_script(variable, service)
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    let mut command = terminal_command(
        "Enter the key",
        &powershell,
        &["-NoProfile", "-EncodedCommand", &encoded],
    )
    .ok_or_else(by_hand)?;
    command.spawn().map_err(|_| by_hand())?;
    Ok(Opened {
        steps: "A window opens. Paste the key there and press Enter. Then close OmniForge and open it again so the key can be used.".to_string(),
    })
}

#[cfg(not(windows))]
fn open_key_window(variable: &str, _service: &str) -> Result<Opened> {
    Err(EngineError::Rule(format!(
        "on Linux the key is set by hand. Add this line to your shell profile, sign in again and open OmniForge again: export {variable}=\"your key\""
    )))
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
pub(crate) fn terminal_command(title: &str, program: &Path, args: &[&str]) -> Option<Command> {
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
pub(crate) fn terminal_command(_title: &str, program: &Path, args: &[&str]) -> Option<Command> {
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
    fn every_tool_has_an_install_page_and_only_packaged_ones_a_command() {
        for id in ToolId::ALL {
            assert!(install_page(id).starts_with("https://"), "{}", id.name());
        }
        assert!(!ToolId::ALL.contains(&ToolId::Other));
        assert_eq!(npm_package(ToolId::OpenCode), Some("opencode-ai"));
        assert_eq!(npm_package(ToolId::Antigravity), None);
        let refused = open_install(ToolId::Antigravity).unwrap_err().to_string();
        assert!(refused.contains("Use its download page"), "{refused}");
    }

    #[test]
    fn a_key_is_known_only_by_whether_its_variable_exists() {
        // PATH is set wherever tests run.
        assert!(key_state("PATH").in_app);
        assert!(key_state("PATH").saved);
        let none = key_state("OMNIFORGE_NO_SUCH_VARIABLE");
        assert!(!none.in_app);
        // Something that is not a variable's name is never looked up.
        assert!(!key_state("x'); Remove-Item y; ('").saved);
        assert!(open_key_entry("sk-secret-123", "Service").is_err());
    }

    #[test]
    fn the_key_window_saves_under_the_variable_and_shows_nothing() {
        let script = key_entry_script("ROUTER_KEY", "Open 'Router' & co");
        assert!(script.contains("Read-Host -AsSecureString"));
        assert!(script.contains("SetEnvironmentVariable('ROUTER_KEY', $plain, 'User')"));
        // The service's name cannot break out of its quotes.
        assert!(script.contains("the key for Open Router  co and"));
    }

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
