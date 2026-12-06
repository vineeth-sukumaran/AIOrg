//! Vendor command-line tools: finding them on the PC and running one
//! session through them.
//!
//! The app only ever starts the vendor's own, unmodified program, which the
//! customer installed and signed in to. It never sees or handles a login.

pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod discovery;
pub mod known;
pub mod opencode;
pub mod other;
pub mod process;
pub mod signin;
pub mod update;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};

pub use discovery::{Discovery, Limit, ModelInfo};
pub use signin::{KeyState, Opened, SignIn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolId {
    ClaudeCode,
    Codex,
    Antigravity,
    OpenCode,
    /// A tool the app knows only through a profile the customer accepted.
    /// Which one is named with the model: `<profile id>` or
    /// `<profile id>::<model>`.
    Other,
}

impl ToolId {
    pub const ALL: [ToolId; 4] = [
        ToolId::ClaudeCode,
        ToolId::Codex,
        ToolId::Antigravity,
        ToolId::OpenCode,
    ];

    /// The tools that can reach a model service the customer added. More
    /// than one, so that such services do not depend on a single tool.
    pub const CARRIERS: [ToolId; 2] = [ToolId::Codex, ToolId::OpenCode];

    pub fn name(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "Claude Code",
            ToolId::Codex => "Codex",
            ToolId::Antigravity => "Antigravity",
            ToolId::OpenCode => "OpenCode",
            ToolId::Other => "Another tool",
        }
    }

    /// Who makes the tool, and which subscription it uses.
    pub fn vendor(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "Anthropic, on your Claude plan",
            ToolId::Codex => "OpenAI, on your ChatGPT plan",
            ToolId::Antigravity => "Google, for Gemini models",
            ToolId::OpenCode => "open source, for the services you add",
            ToolId::Other => "a tool you added",
        }
    }

    /// The program name looked up on the PATH.
    pub fn command(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "claude",
            ToolId::Codex => "codex",
            ToolId::Antigravity => "agy",
            ToolId::OpenCode => "opencode",
            ToolId::Other => "",
        }
    }

    /// What to do when the tool is not on this PC.
    pub fn install_hint(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "Install Claude Code, run claude once and sign in.",
            ToolId::Codex => {
                "Install the Codex command-line tool or the ChatGPT extension for your editor, and sign in."
            }
            ToolId::Antigravity => {
                "Install the Antigravity command-line tool (agy), run it once and sign in with Google."
            }
            ToolId::OpenCode => {
                "Install OpenCode, for example with: npm install -g opencode-ai. It needs no account."
            }
            ToolId::Other => "Add the tool on the product owner step.",
        }
    }
}

/// A tool's program on this PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub path: PathBuf,
    /// Where it was found when it is not on the PATH, in words for the
    /// customer. `None` means it is on the PATH.
    pub found_in: Option<String>,
}

/// What the app found out about one tool on this PC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolInfo {
    pub id: ToolId,
    pub name: String,
    pub vendor: String,
    pub command: String,
    pub installed: bool,
    pub path: Option<String>,
    pub found_in: Option<String>,
    pub version: Option<String>,
    pub install_hint: String,
    /// The tool's own sign-in command, as the customer would type it.
    pub sign_in_command: Option<String>,
    /// The maker's command that installs the tool, when the app can run it
    /// on this PC for the customer.
    pub install_command: Option<String>,
    /// The maker's own page on installing the tool.
    pub install_page: String,
}

/// Finds a tool's program: first on the PATH, then in the places vendors
/// install it without adding it to the PATH.
pub fn find(id: ToolId) -> Option<Located> {
    if id == ToolId::Other {
        return None;
    }
    if let Ok(path) = which::which(id.command()) {
        return Some(Located {
            path,
            found_in: None,
        });
    }
    find_in_known_places(id, &home_dir()?)
}

fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn program_file(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Editors whose extension folder can hold the ChatGPT extension, which
/// ships the Codex program inside it.
const EDITORS: [(&str, &str); 6] = [
    (".vscode", "VS Code"),
    (".vscode-insiders", "VS Code Insiders"),
    (".cursor", "Cursor"),
    (".windsurf", "Windsurf"),
    (".antigravity-ide", "Antigravity IDE"),
    (".antigravity", "Antigravity"),
];

pub(crate) fn find_in_known_places(id: ToolId, home: &Path) -> Option<Located> {
    let first = |places: Vec<(PathBuf, &str)>| {
        places
            .into_iter()
            .find(|(path, _)| path.is_file())
            .map(|(path, found_in)| Located {
                path,
                found_in: Some(found_in.to_string()),
            })
    };

    match id {
        ToolId::Other => None,
        ToolId::ClaudeCode => first(vec![(
            home.join(".local").join("bin").join(program_file("claude")),
            "in your user folder",
        )]),
        ToolId::OpenCode => {
            // The npm package puts a small script on Windows, not a program.
            let name = if cfg!(windows) {
                "opencode.cmd"
            } else {
                "opencode"
            };
            first(vec![
                (
                    home.join("AppData").join("Roaming").join("npm").join(name),
                    "installed with npm",
                ),
                (
                    home.join(".npm-global").join("bin").join(name),
                    "installed with npm",
                ),
                // Where OpenCode's own installer puts it.
                (
                    home.join(".opencode")
                        .join("bin")
                        .join(program_file("opencode")),
                    "in your user folder",
                ),
            ])
        }
        ToolId::Antigravity => {
            let agy = program_file("agy");
            first(vec![
                // Where the Antigravity app keeps its command-line tool.
                (
                    home.join(".gemini").join("bin").join(&agy),
                    "installed with Antigravity",
                ),
                // Where the stand-alone installers put it.
                (
                    home.join(".local").join("bin").join(&agy),
                    "in your user folder",
                ),
                (
                    home.join("AppData")
                        .join("Local")
                        .join("agy")
                        .join("bin")
                        .join(&agy),
                    "in your user folder",
                ),
            ])
        }
        ToolId::Codex => newest_codex(home),
    }
}

/// Codex without a command-line install: the copies its apps keep.
///
/// - The ChatGPT editor extension keeps one at
///   `<editor>/extensions/openai.chatgpt-<version>/bin/<platform>/codex`.
/// - The Codex app keeps one under `~/.codex/plugins/.plugin-appserver`.
///
/// These copies update on their own schedules, and an old Codex can be
/// refused newer models, so the most recently updated copy is used.
fn newest_codex(home: &Path) -> Option<Located> {
    let codex = program_file("codex");
    let mut copies: Vec<Located> = Vec::new();

    copies.push(Located {
        path: home
            .join(".codex")
            .join("plugins")
            .join(".plugin-appserver")
            .join(&codex),
        found_in: Some("installed with the Codex app".to_string()),
    });

    for (folder, editor) in EDITORS {
        let Ok(extensions) = std::fs::read_dir(home.join(folder).join("extensions")) else {
            continue;
        };
        for extension in extensions.flatten() {
            if !extension
                .file_name()
                .to_string_lossy()
                .starts_with("openai.chatgpt-")
            {
                continue;
            }
            let Ok(platforms) = std::fs::read_dir(extension.path().join("bin")) else {
                continue;
            };
            for platform in platforms.flatten() {
                copies.push(Located {
                    path: platform.path().join(&codex),
                    found_in: Some(format!("inside the ChatGPT extension for {editor}")),
                });
            }
        }
    }

    copies
        .into_iter()
        .filter_map(|copy| {
            let meta = std::fs::metadata(&copy.path).ok()?;
            meta.is_file()
                .then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), copy))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, copy)| copy)
}

/// Looks for one tool and asks it for its version.
pub fn detect(id: ToolId) -> ToolInfo {
    let located = find(id);
    let version = located.as_ref().and_then(|l| {
        let out = process::run(
            &l.path,
            &["--version".to_string()],
            None,
            &[],
            None,
            Duration::from_secs(15),
        )
        .ok()??;
        let text = if out.stdout.trim().is_empty() {
            out.stderr
        } else {
            out.stdout
        };
        text.lines().next().map(|l| l.trim().to_string())
    });
    ToolInfo {
        id,
        name: id.name().to_string(),
        vendor: id.vendor().to_string(),
        command: id.command().to_string(),
        installed: located.is_some(),
        path: located.as_ref().map(|l| l.path.display().to_string()),
        sign_in_command: located.as_ref().map(|l| signin::sign_in_command(id, l)),
        found_in: located.and_then(|l| l.found_in),
        version: version.filter(|v| !v.is_empty()),
        install_hint: id.install_hint().to_string(),
        install_command: signin::install_command(id),
        install_page: signin::install_page(id).to_string(),
    }
}

pub fn detect_all() -> Vec<ToolInfo> {
    ToolId::ALL.into_iter().map(detect).collect()
}

/// One piece of work handed to a vendor tool.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionRequest {
    pub prompt: String,
    /// The seat's role card. Sent as extra system instructions where the
    /// tool supports that, otherwise placed before the prompt.
    pub role_card: Option<String>,
    /// The folder the tool works in.
    pub workdir: PathBuf,
    pub model: Option<String>,
    /// Whether the tool may change files in `workdir`.
    pub write_access: bool,
    /// Whether commands the tool runs may use the network, for a session
    /// that may write. The customer approves this once for a stage.
    pub network: bool,
    /// Set when the model belongs to a service the customer added, which
    /// the tool reaches on their behalf.
    pub service: Option<ServiceAccess>,
    /// How to run the tool, for a tool known only through a profile.
    pub profile: Option<crate::profile::Profile>,
    pub timeout: Duration,
}

/// How a tool reaches a model service the customer added. It holds the
/// name of the variable with the key, never the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceAccess {
    pub id: String,
    pub name: String,
    /// The address of the service's API.
    pub base_url: String,
    /// The environment variable the tool reads the key from. None for a
    /// service that needs no key, such as a model server on this PC.
    pub key_variable: Option<String>,
}

/// The name under which a service's model is kept wherever a model name
/// is kept: the service's id, two colons, the model's own name.
pub fn via(service: &str, model: &str) -> String {
    format!("{service}::{model}")
}

/// Splits a kept model name into the service's id, if it names one, and
/// the model's own name.
pub fn split_via(model: &str) -> (Option<&str>, &str) {
    match model.split_once("::") {
        Some((service, name)) if !service.is_empty() && !name.is_empty() => (Some(service), name),
        _ => (None, model),
    }
}

impl SessionRequest {
    /// The prompt with the role card placed before it, for tools that have
    /// no separate option for extra system instructions.
    pub(crate) fn prompt_with_role_card(&self) -> String {
        match &self.role_card {
            Some(card) => format!("{card}\n\n---\n\n{}", self.prompt),
            None => self.prompt.clone(),
        }
    }
}

/// Tokens a session used. `input_tokens` includes the cached ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_input_tokens: u64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cached_input_tokens += other.cached_input_tokens;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionResult {
    pub text: String,
    pub session_id: Option<String>,
    pub model: Option<String>,
    pub usage: Usage,
    /// The tool's own cost estimate, when it reports one.
    pub cost_usd: Option<f64>,
}

/// Whether a tool has a way to write that is held to the work folder and
/// needs no approval while it runs. Checked on a customer's PC on
/// 6 December 2026: Codex 0.167 (`--sandbox workspace-write`) and
/// Antigravity's agy 1.5.25 (its sandbox with accept-edits). Claude Code's
/// accept-edits mode was not checked for where commands may write, OpenCode
/// has no sandbox, and a tool known through a profile runs read-only.
pub fn can_write(tool: ToolId) -> bool {
    matches!(tool, ToolId::Codex | ToolId::Antigravity)
}

/// The names a tool might accept for a model name the customer typed, the
/// typed one first. Only a tool that does not list its models needs this.
pub fn model_names(tool: ToolId, typed: &str) -> Vec<String> {
    match tool {
        ToolId::ClaudeCode => claude::model_names(typed),
        _ => vec![typed.trim().to_string()],
    }
}

/// Runs sessions through one vendor tool.
pub trait Connector: Send + Sync {
    fn tool(&self) -> ToolId;
    fn run(&self, request: &SessionRequest) -> Result<SessionResult>;
    /// Asks the tool about itself: sign-in, plan, models and limits. This
    /// runs no session and uses none of the customer's plan.
    fn discover(&self) -> Discovery;
}

/// Runs one of a tool's own reporting commands, with a short time limit.
pub(crate) fn report(program: &Path, args: &[&str]) -> Option<process::Output> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    process::run(program, &args, None, &[], None, Duration::from_secs(45))
        .ok()
        .flatten()
}

/// The connector for a tool installed on this PC.
pub fn connector(id: ToolId) -> Result<Box<dyn Connector>> {
    Ok(match id {
        ToolId::ClaudeCode => Box::new(claude::ClaudeCode::locate()?),
        ToolId::Codex => Box::new(codex::Codex::locate()?),
        ToolId::Antigravity => Box::new(antigravity::Antigravity::locate()?),
        ToolId::OpenCode => Box::new(opencode::OpenCode::locate()?),
        ToolId::Other => Box::new(other::Other),
    })
}

pub(crate) fn locate(id: ToolId) -> Result<PathBuf> {
    find(id)
        .map(|l| l.path)
        .ok_or_else(|| EngineError::ToolMissing {
            tool: id.name().to_string(),
        })
}

/// What to report when a tool stopped without explaining itself in its
/// normal output: the end of its error output, or of its output.
pub(crate) fn failure_detail(output: &process::Output) -> String {
    let detail = tail(&output.stderr, 6);
    if detail.is_empty() {
        tail(&output.stdout, 6)
    } else {
        detail
    }
}

/// The last non-empty lines of a program's output, for messages.
pub(crate) fn tail(text: &str, lines: usize) -> String {
    let kept: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = kept.len().saturating_sub(lines);
    kept[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "stand-in").unwrap();
    }

    #[test]
    fn detection_reports_every_known_tool() {
        let all = detect_all();
        assert_eq!(all.len(), ToolId::ALL.len());
        for info in all {
            assert_eq!(info.installed, info.path.is_some());
            assert!(!info.install_hint.is_empty());
        }
    }

    #[test]
    fn nothing_is_found_in_an_empty_home() {
        let home = tempfile::tempdir().unwrap();
        for id in ToolId::ALL {
            assert_eq!(find_in_known_places(id, home.path()), None);
        }
    }

    #[test]
    fn finds_agy_where_the_antigravity_app_keeps_it() {
        let home = tempfile::tempdir().unwrap();
        let agy = home
            .path()
            .join(".gemini")
            .join("bin")
            .join(program_file("agy"));
        touch(&agy);
        let found = find_in_known_places(ToolId::Antigravity, home.path()).unwrap();
        assert_eq!(found.path, agy);
        assert_eq!(
            found.found_in.as_deref(),
            Some("installed with Antigravity")
        );
    }

    #[test]
    fn finds_claude_in_the_user_folder() {
        let home = tempfile::tempdir().unwrap();
        let claude = home
            .path()
            .join(".local")
            .join("bin")
            .join(program_file("claude"));
        touch(&claude);
        let found = find_in_known_places(ToolId::ClaudeCode, home.path()).unwrap();
        assert_eq!(found.path, claude);
    }

    #[test]
    fn finds_codex_inside_the_newest_chatgpt_extension() {
        let home = tempfile::tempdir().unwrap();
        let codex = program_file("codex");
        let extensions = home.path().join(".vscode").join("extensions");
        let old = extensions
            .join("openai.chatgpt-1.0.0-win32-x64")
            .join("bin")
            .join("windows-x86_64")
            .join(&codex);
        let new = extensions
            .join("openai.chatgpt-2.0.0-win32-x64")
            .join("bin")
            .join("windows-x86_64")
            .join(&codex);
        touch(&old);
        touch(&new);
        // An unrelated extension with the same file name is ignored.
        touch(
            &extensions
                .join("someone.else-9.9.9")
                .join("bin")
                .join("x")
                .join(&codex),
        );
        let earlier = std::time::SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(earlier)
            .unwrap();

        let found = find_in_known_places(ToolId::Codex, home.path()).unwrap();
        assert_eq!(found.path, new);
        assert_eq!(
            found.found_in.as_deref(),
            Some("inside the ChatGPT extension for VS Code")
        );
    }

    #[test]
    fn a_newer_codex_app_copy_wins_over_an_older_extension_copy() {
        let home = tempfile::tempdir().unwrap();
        let codex = program_file("codex");
        let in_extension = home
            .path()
            .join(".cursor")
            .join("extensions")
            .join("openai.chatgpt-1.0.0")
            .join("bin")
            .join("linux-x86_64")
            .join(&codex);
        let in_app = home
            .path()
            .join(".codex")
            .join("plugins")
            .join(".plugin-appserver")
            .join(&codex);
        touch(&in_extension);
        touch(&in_app);
        let earlier = std::time::SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&in_extension)
            .unwrap()
            .set_modified(earlier)
            .unwrap();

        let found = find_in_known_places(ToolId::Codex, home.path()).unwrap();
        assert_eq!(found.path, in_app);
        assert_eq!(
            found.found_in.as_deref(),
            Some("installed with the Codex app")
        );
    }

    #[test]
    fn the_role_card_goes_before_the_prompt() {
        let mut request = SessionRequest {
            prompt: "hello".into(),
            role_card: None,
            workdir: PathBuf::from("."),
            model: None,
            write_access: false,
            network: false,
            service: None,
            profile: None,
            timeout: Duration::from_secs(1),
        };
        assert_eq!(request.prompt_with_role_card(), "hello");
        request.role_card = Some("You are the product owner.".into());
        let prompt = request.prompt_with_role_card();
        assert!(prompt.starts_with("You are the product owner."));
        assert!(prompt.ends_with("hello"));
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\n\nb\nc\n", 2), "b\nc");
        assert_eq!(tail("", 3), "");
    }
}
