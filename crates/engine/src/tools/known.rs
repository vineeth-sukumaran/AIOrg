//! Command-line AI tools the app knows by name without having a connector
//! for them. It knows who makes a tool and how it is installed, signed in
//! to and updated. How to run it is not written here: that is read from the
//! tool's own help text on the customer's PC (see `profile`), because these
//! tools change often.
//!
//! The table is a convenience, not a gate. Any command-line tool can be
//! added by its command; a tool in the table is also looked for, and gets
//! its buttons.

use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::signin::{self, Opened};
use crate::error::{EngineError, Result};

/// One tool the app knows by name.
pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    /// The command as typed in a terminal.
    pub command: &'static str,
    /// The maker's npm package, when the tool can be installed with npm.
    pub npm_package: Option<&'static str>,
    /// The maker's page about installing it.
    pub page: &'static str,
    /// The arguments of the tool's own sign-in.
    pub sign_in: &'static [&'static str],
    /// The arguments of the tool's own update.
    pub update: &'static [&'static str],
    /// The word the maker's desktop programs carry in their names. Such a
    /// program is not this tool, but it is why a customer may say the tool
    /// is installed.
    pub app_word: &'static str,
}

/// Checked against the makers' own pages on 6 December 2026.
///
/// Grok Build: docs.grok.com/build/overview (the `grok` command, `grok
/// update`), docs.grok.com/build/cli/reference (`grok login`), and the npm
/// package the maker's repository names. Grok Bot, the same maker's desktop
/// app, has no command (looked at 1.7.0 on Windows).
pub const KNOWN: [Known; 1] = [Known {
    id: "grok",
    name: "Grok Build",
    maker: "SpaceXAI",
    command: "grok",
    npm_package: Some("@xai-official/grok"),
    page: "https://docs.grok.com/build/overview",
    sign_in: &["login"],
    update: &["update"],
    app_word: "grok",
}];

pub fn known(id: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.id == id)
}

/// A known tool as it stands on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownTool {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub command: String,
    /// Where the command is, when it is on this PC.
    pub path: Option<String>,
    pub version: Option<String>,
    /// Installed desktop programs of the same maker. They are not the
    /// command-line tool, and the app cannot start them.
    pub apps: Vec<String>,
    /// The command that installs the tool, if this PC has what it needs.
    pub install_command: Option<String>,
    pub page: String,
}

/// What a window for a known tool is opened to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Install,
    SignIn,
    Update,
}

/// Looks for every known tool on this PC.
pub fn look() -> Vec<KnownTool> {
    let programs = installed_programs();
    KNOWN.iter().map(|k| found(k, &programs)).collect()
}

fn found(known: &Known, programs: &[String]) -> KnownTool {
    let path = super::process::find_command(known.command);
    let version = path.as_deref().and_then(version_of);
    KnownTool {
        id: known.id.to_string(),
        name: known.name.to_string(),
        maker: known.maker.to_string(),
        command: known.command.to_string(),
        path: path.map(|p| p.display().to_string()),
        version,
        apps: programs_named(known.app_word, programs),
        install_command: install_command(known),
        page: known.page.to_string(),
    }
}

fn install_command(known: &Known) -> Option<String> {
    let package = known.npm_package?;
    which::which("npm").ok()?;
    Some(format!("npm install -g {package}"))
}

fn version_of(program: &Path) -> Option<String> {
    let out = super::process::run(
        program,
        &["--version".to_string()],
        None,
        &[],
        None,
        Duration::from_secs(20),
    )
    .ok()??;
    let line = out.stdout.lines().find(|l| !l.trim().is_empty())?;
    Some(line.trim().chars().take(60).collect())
}

/// The installed programs that carry a word in their name, as a whole
/// word: "Grok Bot 1.7.0" carries "grok", "ngrok" does not.
pub fn programs_named(word: &str, programs: &[String]) -> Vec<String> {
    let mut named: Vec<String> = programs
        .iter()
        .filter(|name| {
            name.split(|c: char| !c.is_alphanumeric())
                .any(|part| part.eq_ignore_ascii_case(word))
        })
        .cloned()
        .collect();
    named.sort();
    named.dedup();
    named
}

/// What to tell a customer who named a command that is not on this PC.
/// A desktop program of that name explains why they expected it.
pub fn not_found(command: &str, programs: &[String]) -> String {
    let plain = !command.is_empty() && command.chars().all(|c| c.is_alphanumeric() || c == '-');
    let apps = if plain {
        programs_named(command, programs)
    } else {
        Vec::new()
    };
    let mut said = format!("there is no command named {command} on this PC");
    if apps.is_empty() {
        said.push_str(". Enter the command as you would type it in a terminal");
        return said;
    }
    said.push_str(&format!(
        ". {} installed, but {} and not a command OmniForge can start",
        match apps.as_slice() {
            [one] => format!("{one} is"),
            many => format!("{} are", many.join(" and ")),
        },
        if apps.len() == 1 {
            "it is a desktop app"
        } else {
            "they are desktop apps"
        }
    ));
    if let Some(k) = KNOWN
        .iter()
        .find(|k| k.app_word.eq_ignore_ascii_case(command))
    {
        said.push_str(&format!(
            ". The command-line tool of the same maker is {}",
            k.name
        ));
    }
    said
}

/// The names of the programs installed on this PC, as Windows lists them
/// under "Installed apps". Names only; nothing else is read.
#[cfg(windows)]
pub fn installed_programs() -> Vec<String> {
    const SCRIPT: &str = "Get-ItemProperty \
        'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*',\
        'HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*',\
        'HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*' \
        -ErrorAction SilentlyContinue | ForEach-Object { $_.DisplayName } | Where-Object { $_ }";
    which::which("powershell")
        .ok()
        .and_then(|powershell| {
            super::process::run(
                &powershell,
                &[
                    "-NoProfile".to_string(),
                    "-Command".to_string(),
                    SCRIPT.to_string(),
                ],
                None,
                &[],
                None,
                Duration::from_secs(30),
            )
            .ok()?
        })
        .map(|out| program_names(&out.stdout))
        .unwrap_or_default()
}

/// The names of the programs installed on this PC, from the desktop
/// entries Linux keeps for them. Names only; nothing else is read.
#[cfg(not(windows))]
pub fn installed_programs() -> Vec<String> {
    let mut folders = vec![
        std::path::PathBuf::from("/usr/share/applications"),
        std::path::PathBuf::from("/usr/local/share/applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        folders.push(Path::new(&home).join(".local/share/applications"));
    }
    let mut names = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(entry.path())
                && let Some(name) = text.lines().find_map(|l| l.strip_prefix("Name="))
            {
                names.push(name.to_string());
            }
        }
    }
    program_names(&names.join("\n"))
}

fn program_names(lines: &str) -> Vec<String> {
    let mut names: Vec<String> = lines
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The program and arguments a window runs for a known tool, and what the
/// customer is told to do in it.
fn window(
    known: &Known,
    action: Action,
) -> Result<(std::path::PathBuf, Vec<&'static str>, String)> {
    let tool = || {
        super::process::find_command(known.command).ok_or_else(|| EngineError::ToolMissing {
            tool: known.name.to_string(),
        })
    };
    match action {
        Action::Install => {
            let package = known.npm_package.ok_or_else(|| {
                EngineError::Rule(format!(
                    "{} has no install command the app can run. Use its install page",
                    known.name
                ))
            })?;
            let npm = which::which("npm").map_err(|_| {
                EngineError::Rule(format!(
                    "npm is not on this PC, so {} cannot be installed from here. Use its install page",
                    known.name
                ))
            })?;
            Ok((
                npm,
                vec!["install", "-g", package],
                format!(
                    "A window opens and installs {}. When it has finished, press a key in the window to close it. OmniForge then looks for the tool by itself.",
                    known.name
                ),
            ))
        }
        Action::SignIn => Ok((
            tool()?,
            known.sign_in.to_vec(),
            format!(
                "A window opens with {}'s own sign-in. Finish it there and in your browser, then press a key in the window to close it. OmniForge then tests the tool by itself.",
                known.name
            ),
        )),
        Action::Update => Ok((
            tool()?,
            known.update.to_vec(),
            format!(
                "A window opens and {} updates itself. When it has finished, press a key in the window to close it.",
                known.name
            ),
        )),
    }
}

/// Opens a window that installs, signs in to or updates a known tool with
/// the maker's own command. The window is handed back so that the app can
/// tell when the customer has closed it.
pub fn open(id: &str, action: Action) -> Result<(Opened, Child)> {
    let known = known(id)
        .ok_or_else(|| EngineError::Rule(format!("OmniForge does not know a tool called {id}")))?;
    let (program, args, steps) = window(known, action)?;
    let title = match action {
        Action::Install => format!("Install {}", known.name),
        Action::SignIn => format!("Sign in to {}", known.name),
        Action::Update => format!("Update {}", known.name),
    };
    let by_hand = || {
        EngineError::Rule(format!(
            "the window could not be opened. Open a terminal yourself and run: {} {}",
            if action == Action::Install {
                "npm"
            } else {
                known.command
            },
            args.join(" ")
        ))
    };
    let mut command: Command =
        signin::terminal_command(&title, &program, &args).ok_or_else(by_hand)?;
    let child = command.spawn().map_err(|_| by_hand())?;
    Ok((Opened { steps }, child))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs() -> Vec<String> {
        ["Grok Bot 1.7.0", "ngrok", "Notepad++", "Grok Bot 1.7.0"]
            .map(String::from)
            .to_vec()
    }

    #[test]
    fn a_program_carries_a_word_only_as_a_whole_word() {
        assert_eq!(programs_named("grok", &programs()), ["Grok Bot 1.7.0"]);
        assert_eq!(programs_named("GROK", &programs()), ["Grok Bot 1.7.0"]);
        assert!(programs_named("rok", &programs()).is_empty());
        assert_eq!(programs_named("ngrok", &programs()), ["ngrok"]);
    }

    #[test]
    fn a_desktop_app_is_told_apart_from_the_command() {
        assert_eq!(
            not_found("grok", &programs()),
            "there is no command named grok on this PC. Grok Bot 1.7.0 is installed, but it is a desktop app and not a command OmniForge can start. The command-line tool of the same maker is Grok Build"
        );
        assert_eq!(
            not_found("kimi", &programs()),
            "there is no command named kimi on this PC. Enter the command as you would type it in a terminal"
        );
        // Something that is not a plain name is never looked up as a program.
        assert!(not_found("C:\\tools\\grok.exe", &programs()).ends_with("in a terminal"));
    }

    #[test]
    fn a_known_tool_that_is_missing_is_still_described() {
        let known = Known {
            id: "nothere",
            name: "Not Here",
            maker: "Nobody",
            command: "omniforge-no-such-command",
            npm_package: None,
            page: "https://example.com",
            sign_in: &["login"],
            update: &["update"],
            app_word: "grok",
        };
        let tool = found(&known, &programs());
        assert_eq!(tool.path, None);
        assert_eq!(tool.version, None);
        assert_eq!(tool.apps, ["Grok Bot 1.7.0"]);
        assert_eq!(tool.install_command, None);
        // Nothing can be signed in to or updated before it is installed,
        // and without a package nothing can be installed from here.
        assert!(matches!(
            window(&known, Action::SignIn),
            Err(EngineError::ToolMissing { .. })
        ));
        let refused = window(&known, Action::Install).unwrap_err().to_string();
        assert!(refused.contains("Use its install page"), "{refused}");
    }

    #[test]
    fn every_known_tool_names_its_own_commands() {
        for k in KNOWN {
            assert!(k.page.starts_with("https://"), "{}", k.name);
            assert!(!k.sign_in.is_empty() && !k.update.is_empty(), "{}", k.name);
            // A known tool is never one the app has a connector for.
            assert!(
                super::super::ToolId::ALL
                    .iter()
                    .all(|t| t.command() != k.command),
                "{}",
                k.name
            );
        }
        assert_eq!(known("grok").unwrap().sign_in, ["login"]);
        assert!(open("nothing", Action::Update).is_err());
    }
}
