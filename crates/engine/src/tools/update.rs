//! Keeping the customer's tools up to date. For every tool on the PC the
//! app says which version is installed, which is the newest its maker
//! publishes, and offers one button that runs the maker's own update.
//!
//! The newest version comes from the maker's package on npm, asked with
//! the customer's own npm. Nothing is downloaded by the app itself.

use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::signin::{self, Opened};
use super::{ToolId, known, process};
use crate::error::{EngineError, Result};

/// What the app knows about one tool's version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    /// The tool: a built-in one by its id ("ClaudeCode"), a known one by
    /// its own ("grok").
    pub id: String,
    pub name: String,
    /// The version number the tool reports.
    pub installed: Option<String>,
    /// The newest version its maker publishes, when that could be asked.
    pub latest: Option<String>,
    /// True when the maker publishes a newer version than the one here.
    pub newer: bool,
    /// What one click runs, as the customer would type it.
    pub command: Option<String>,
    /// What the command means for this tool, or why there is none.
    pub note: Option<String>,
}

/// A tool as far as updating it is concerned.
struct Tool {
    id: String,
    name: String,
    path: PathBuf,
    version: Option<String>,
    /// Where it was found when it came with another program.
    came_with: Option<String>,
    npm_package: Option<&'static str>,
    /// The arguments of the tool's own update command.
    own: Option<&'static [&'static str]>,
}

/// The tool's own update command, where its help lists one. Read on the
/// customer's PC on 6 December 2026: Claude Code 2.1.104 (`update`),
/// Antigravity's agy 1.5.25 (`update`: "Update CLI"). Codex has none.
/// OpenCode is installed with npm and updated the same way.
fn own_update(id: ToolId) -> Option<&'static [&'static str]> {
    match id {
        ToolId::ClaudeCode | ToolId::Antigravity => Some(&["update"]),
        ToolId::Codex | ToolId::OpenCode | ToolId::Other => None,
    }
}

fn tools() -> Vec<Tool> {
    let mut found = Vec::new();
    for id in ToolId::ALL {
        let info = super::detect(id);
        let Some(path) = info.path else { continue };
        found.push(Tool {
            id: format!("{id:?}"),
            name: id.name().to_string(),
            path: PathBuf::from(path),
            version: info.version,
            came_with: info.found_in,
            npm_package: signin::npm_package(id),
            own: own_update(id),
        });
    }
    for tool in known::look() {
        let (Some(path), Some(k)) = (tool.path, known::known(&tool.id)) else {
            continue;
        };
        found.push(Tool {
            id: tool.id,
            name: tool.name,
            path: PathBuf::from(path),
            version: tool.version,
            came_with: None,
            npm_package: k.npm_package,
            own: Some(k.update),
        });
    }
    found
}

/// The version number in what a tool prints: "2.1.104 (Claude Code)" and
/// "codex-cli 0.167.0-alpha.3.2" give 2.1.104 and 0.167.0.
pub fn version_number(text: &str) -> Option<String> {
    let mut best: Option<&str> = None;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let run = text[start..i].trim_end_matches('.');
            if run.contains('.') {
                best = Some(run);
                break;
            }
        } else {
            i += 1;
        }
    }
    best.map(str::to_string)
}

/// Whether version `a` is newer than `b`, number by number.
pub fn is_newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.split('.').filter_map(|p| p.parse().ok()).collect() };
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

/// Whether a program was installed by npm as this package: its launcher,
/// or the program it points to, sits in the package's folder.
fn installed_by_npm(program: &Path, package: &str) -> bool {
    let folder = format!("node_modules/{package}");
    let inside = |p: &str| p.replace('\\', "/").contains(&folder);
    if inside(&program.display().to_string()) {
        return true;
    }
    if let Ok(real) = std::fs::canonicalize(program)
        && inside(&real.display().to_string())
    {
        return true;
    }
    // On Windows npm writes a small launcher that names the program.
    std::fs::read_to_string(program)
        .ok()
        .filter(|text| text.len() < 20_000)
        .is_some_and(|text| inside(&text))
}

/// The program and arguments that update a tool, what they mean for it,
/// and why there are none if there are none.
fn plan(tool: &Tool, npm: Option<&Path>) -> (Option<(PathBuf, Vec<String>)>, Option<String>) {
    let with_npm = |package: &str| {
        npm.map(|npm| {
            (
                npm.to_path_buf(),
                vec![
                    "install".to_string(),
                    "-g".to_string(),
                    format!("{package}@latest"),
                ],
            )
        })
    };
    if let Some(package) = tool.npm_package
        && installed_by_npm(&tool.path, package)
        && let Some(run) = with_npm(package)
    {
        return (Some(run), None);
    }
    if let Some(own) = tool.own {
        let args = own.iter().map(|a| a.to_string()).collect();
        return (Some((tool.path.clone(), args)), None);
    }
    match (&tool.came_with, tool.npm_package) {
        (Some(with), Some(package)) => match with_npm(package) {
            Some(run) => (
                Some(run),
                Some(format!(
                    "Yours is the copy {with}. This installs the maker's newest {} beside it, and OmniForge then uses the newer one.",
                    tool.name
                )),
            ),
            None => (
                None,
                Some(format!(
                    "Yours is the copy {with}. It is updated together with that program."
                )),
            ),
        },
        (Some(with), None) => (
            None,
            Some(format!(
                "Yours is the copy {with}. It is updated together with that program."
            )),
        ),
        (None, _) => (
            None,
            Some("OmniForge does not know this tool's update command. Update it the way you installed it.".to_string()),
        ),
    }
}

/// The newest version of a package its maker has published on npm.
fn latest_on_npm(npm: &Path, package: &str) -> Option<String> {
    let out = process::run(
        npm,
        &[
            "view".to_string(),
            package.to_string(),
            "version".to_string(),
        ],
        None,
        &[],
        None,
        Duration::from_secs(40),
    )
    .ok()??;
    if !out.success() {
        return None;
    }
    version_number(out.stdout.trim())
}

fn shown(program: &Path, args: &[String], tool: &Tool) -> String {
    let name = if program == tool.path {
        tool.path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| tool.name.clone())
    } else {
        "npm".to_string()
    };
    format!("{name} {}", args.join(" "))
}

/// Looks at every tool on this PC: its version, the newest one, and how it
/// is updated. Asks npm about each, which takes a few seconds.
pub fn check() -> Vec<Update> {
    let npm = which::which("npm").ok();
    let found = tools();
    std::thread::scope(|scope| {
        let asked: Vec<_> = found
            .iter()
            .map(|tool| {
                let npm = npm.as_deref();
                scope.spawn(move || describe(tool, npm, latest_on_npm))
            })
            .collect();
        asked
            .into_iter()
            .filter_map(|thread| thread.join().ok())
            .collect()
    })
}

fn describe(
    tool: &Tool,
    npm: Option<&Path>,
    latest_of: impl Fn(&Path, &str) -> Option<String>,
) -> Update {
    let installed = tool.version.as_deref().and_then(version_number);
    let latest = match (npm, tool.npm_package) {
        (Some(npm), Some(package)) => latest_of(npm, package),
        _ => None,
    };
    let newer = match (&latest, &installed) {
        (Some(latest), Some(installed)) => is_newer(latest, installed),
        _ => false,
    };
    let (run, note) = plan(tool, npm);
    Update {
        id: tool.id.clone(),
        name: tool.name.clone(),
        installed,
        latest,
        newer,
        command: run
            .as_ref()
            .map(|(program, args)| shown(program, args, tool)),
        note,
    }
}

/// Opens a window that updates a tool with its maker's own command. The
/// window is handed back so the app can tell when it has been closed.
pub fn open(id: &str) -> Result<(Opened, Child)> {
    let tool =
        tools()
            .into_iter()
            .find(|t| t.id == id)
            .ok_or_else(|| EngineError::ToolMissing {
                tool: id.to_string(),
            })?;
    let npm = which::which("npm").ok();
    let (run, note) = plan(&tool, npm.as_deref());
    let (program, args) = run.ok_or_else(|| {
        EngineError::Rule(
            note.unwrap_or_else(|| format!("{} has no update command the app can run", tool.name)),
        )
    })?;
    let line = shown(&program, &args, &tool);
    let by_hand = || {
        EngineError::Rule(format!(
            "the update window could not be opened. Open a terminal yourself and run: {line}"
        ))
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut command = signin::terminal_command(&format!("Update {}", tool.name), &program, &args)
        .ok_or_else(by_hand)?;
    let child = command.spawn().map_err(|_| by_hand())?;
    Ok((
        Opened {
            steps: format!(
                "A window opens and updates {}. When it has finished, press a key in the window to close it. OmniForge then checks the version by itself.",
                tool.name
            ),
        },
        child,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(path: &str) -> Tool {
        Tool {
            id: "ClaudeCode".into(),
            name: "Claude Code".into(),
            path: PathBuf::from(path),
            version: Some("2.1.104 (Claude Code)".into()),
            came_with: None,
            npm_package: Some("@anthropic-ai/claude-code"),
            own: Some(&["update"]),
        }
    }

    #[test]
    fn the_version_number_is_read_from_what_a_tool_prints() {
        assert_eq!(
            version_number("2.1.104 (Claude Code)").as_deref(),
            Some("2.1.104")
        );
        assert_eq!(
            version_number("codex-cli 0.167.0-alpha.3.2").as_deref(),
            Some("0.167.0")
        );
        assert_eq!(version_number("1.19.6").as_deref(), Some("1.19.6"));
        assert_eq!(
            version_number("grok 9.9.9 (stand-in)").as_deref(),
            Some("9.9.9")
        );
        assert_eq!(version_number("version 7"), None);
        assert_eq!(version_number("no number"), None);
    }

    #[test]
    fn versions_compare_number_by_number() {
        assert!(is_newer("2.1.337", "2.1.104"));
        assert!(is_newer("0.174.0", "0.167.0"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(is_newer("2.0", "1.99.99"));
        assert!(!is_newer("1.19.6", "1.19.6"));
        assert!(!is_newer("1.19", "1.19.0"));
        assert!(!is_newer("2.1.104", "2.1.337"));
    }

    #[test]
    fn a_tool_with_its_own_update_command_uses_it() {
        let claude = tool("/home/someone/.local/bin/claude");
        let npm = Path::new("/usr/bin/npm");
        let told = describe(&claude, Some(npm), |_, package| {
            assert_eq!(package, "@anthropic-ai/claude-code");
            Some("2.1.337".into())
        });
        assert_eq!(told.installed.as_deref(), Some("2.1.104"));
        assert_eq!(told.latest.as_deref(), Some("2.1.337"));
        assert!(told.newer);
        assert_eq!(told.command.as_deref(), Some("claude update"));
        assert_eq!(told.note, None);
    }

    #[test]
    fn a_tool_installed_by_npm_is_updated_by_npm() {
        let mut opencode = tool("/usr/lib/node_modules/opencode-ai/bin/opencode");
        opencode.npm_package = Some("opencode-ai");
        opencode.own = None;
        opencode.version = Some("1.19.6".into());
        let npm = Path::new("/usr/bin/npm");
        let told = describe(&opencode, Some(npm), |_, _| Some("1.19.6".into()));
        assert!(!told.newer);
        assert_eq!(
            told.command.as_deref(),
            Some("npm install -g opencode-ai@latest")
        );
        // Windows launchers use backslashes.
        assert!(installed_by_npm(
            Path::new(
                "C:\\Users\\x\\AppData\\Roaming\\npm\\node_modules\\opencode-ai\\bin\\opencode.exe"
            ),
            "opencode-ai"
        ));
        assert!(!installed_by_npm(
            Path::new("/usr/bin/opencode-ai-not"),
            "opencode-ai"
        ));
    }

    #[test]
    fn a_copy_that_came_with_another_program_says_so() {
        let mut codex = tool("/somewhere/app/codex");
        codex.name = "Codex".into();
        codex.npm_package = Some("@openai/codex");
        codex.own = None;
        codex.came_with = Some("installed with the Codex app".into());
        codex.version = Some("codex-cli 0.167.0-alpha.3.2".into());
        let npm = Path::new("/usr/bin/npm");
        let told = describe(&codex, Some(npm), |_, _| Some("0.174.0".into()));
        assert!(told.newer);
        assert_eq!(
            told.command.as_deref(),
            Some("npm install -g @openai/codex@latest")
        );
        assert!(told.note.unwrap().contains("beside it"));

        // Without npm there is nothing to run, and nothing to compare with.
        let told = describe(&codex, None, |_, _| panic!("npm is not there"));
        assert!(!told.newer);
        assert_eq!(told.latest, None);
        assert_eq!(told.command, None);
        assert!(
            told.note
                .unwrap()
                .contains("updated together with that program")
        );

        // A tool whose maker publishes no package still has its own command.
        let mut agy = tool("/somewhere/bin/agy");
        agy.npm_package = None;
        agy.came_with = Some("installed with Antigravity".into());
        let told = describe(&agy, Some(npm), |_, _| panic!("no package to ask about"));
        assert_eq!(told.latest, None);
        assert_eq!(told.command.as_deref(), Some("agy update"));
    }
}
