//! Usage records. The budget unit is quota, not money: vendors do not
//! publish plan limits in tokens, so the app records what each session
//! used and measures what each plan yields.

use serde::{Deserialize, Serialize};

use crate::ids;
use crate::tools::{ToolId, Usage};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageEntry {
    pub tool: ToolId,
    /// The seat that ran the session, or `None` for a connection test.
    pub seat: Option<String>,
    pub usage: Usage,
    pub cost_usd: Option<f64>,
    pub at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageLedger {
    pub entries: Vec<UsageEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolTotals {
    pub sessions: u64,
    pub usage: Usage,
}

impl UsageLedger {
    pub fn record(
        &mut self,
        tool: ToolId,
        seat: Option<&str>,
        usage: Usage,
        cost_usd: Option<f64>,
    ) {
        self.entries.push(UsageEntry {
            tool,
            seat: seat.map(str::to_string),
            usage,
            cost_usd,
            at: ids::now(),
        });
    }

    pub fn totals(&self, tool: ToolId) -> ToolTotals {
        let mut totals = ToolTotals::default();
        for entry in self.entries.iter().filter(|e| e.tool == tool) {
            totals.sessions += 1;
            totals.usage.add(entry.usage);
        }
        totals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_are_kept_per_tool() {
        let mut ledger = UsageLedger::default();
        let u = |i, o| Usage {
            input_tokens: i,
            output_tokens: o,
            cached_input_tokens: 0,
        };
        ledger.record(ToolId::ClaudeCode, Some("seat-1"), u(100, 10), Some(0.01));
        ledger.record(ToolId::ClaudeCode, None, u(50, 5), None);
        ledger.record(ToolId::Codex, None, u(7, 1), None);

        let claude = ledger.totals(ToolId::ClaudeCode);
        assert_eq!(claude.sessions, 2);
        assert_eq!(claude.usage.input_tokens, 150);
        assert_eq!(claude.usage.output_tokens, 15);
        assert_eq!(ledger.totals(ToolId::Antigravity), ToolTotals::default());
    }
}
