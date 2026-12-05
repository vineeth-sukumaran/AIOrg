//! Vendor command-line tools: finding them on the PC and running one
//! session through them.
//!
//! The app only ever starts the vendor's own, unmodified program, which the
//! customer installed and signed in to. It never sees or handles a login.

pub mod claude;
pub mod codex;
pub mod process;

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolId {
    ClaudeCode,
    Codex,
    GeminiCli,
    Antigravity,
}

impl ToolId {
    pub const ALL: [ToolId; 4] = [
        ToolId::ClaudeCode,
        ToolId::Codex,
        ToolId::GeminiCli,
        ToolId::Antigravity,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "Claude Code",
            ToolId::Codex => "Codex",
            ToolId::GeminiCli => "Gemini CLI",
            ToolId::Antigravity => "Antigravity",
        }
    }

    pub fn vendor(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "Anthropic",
            ToolId::Codex => "OpenAI",
            ToolId::GeminiCli | ToolId::Antigravity => "Google",
        }
    }

    /// The program name looked up on the PATH.
    pub fn command(self) -> &'static str {
        match self {
            ToolId::ClaudeCode => "claude",
            ToolId::Codex => "codex",
            ToolId::GeminiCli => "gemini",
            ToolId::Antigravity => "agy",
        }
    }

    /// Whether this build can run sessions through the tool. Tools without
    /// a connector are detected and shown, but cannot hold a seat yet.
    pub fn has_connector(self) -> bool {
        matches!(self, ToolId::ClaudeCode | ToolId::Codex)
    }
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
    pub version: Option<String>,
    pub has_connector: bool,
}

/// Looks for one tool on the PATH and asks it for its version.
pub fn detect(id: ToolId) -> ToolInfo {
    let found = which::which(id.command()).ok();
    let version = found.as_ref().and_then(|path| {
        let out = process::run(
            path,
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
        installed: found.is_some(),
        path: found.map(|p| p.display().to_string()),
        version: version.filter(|v| !v.is_empty()),
        has_connector: id.has_connector(),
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
    pub timeout: Duration,
}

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

/// Runs sessions through one vendor tool.
pub trait Connector: Send + Sync {
    fn tool(&self) -> ToolId;
    fn run(&self, request: &SessionRequest) -> Result<SessionResult>;
}

/// The connector for a tool installed on this PC.
pub fn connector(id: ToolId) -> Result<Box<dyn Connector>> {
    match id {
        ToolId::ClaudeCode => Ok(Box::new(claude::ClaudeCode::locate()?)),
        ToolId::Codex => Ok(Box::new(codex::Codex::locate()?)),
        other => Err(EngineError::NoConnector {
            tool: other.name().to_string(),
        }),
    }
}

pub(crate) fn locate(id: ToolId) -> Result<PathBuf> {
    which::which(id.command()).map_err(|_| EngineError::ToolMissing {
        tool: id.name().to_string(),
    })
}

/// The last non-empty lines of a program's error output, for messages.
pub(crate) fn tail(text: &str, lines: usize) -> String {
    let kept: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = kept.len().saturating_sub(lines);
    kept[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tools_with_connectors_can_hold_seats() {
        assert!(ToolId::ClaudeCode.has_connector());
        assert!(ToolId::Codex.has_connector());
        assert!(!ToolId::GeminiCli.has_connector());
        assert!(connector(ToolId::Antigravity).is_err());
    }

    #[test]
    fn detection_reports_every_known_tool() {
        let all = detect_all();
        assert_eq!(all.len(), ToolId::ALL.len());
        for info in all {
            assert_eq!(info.installed, info.path.is_some());
        }
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\n\nb\nc\n", 2), "b\nc");
        assert_eq!(tail("", 3), "");
    }
}
