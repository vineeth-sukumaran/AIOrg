//! Knowledge claims and the trust ladder.
//!
//! Experience stays private to a seat. Knowledge is what a seat publishes,
//! and it spreads only as far as it has been confirmed.

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::ids;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Trust {
    /// Noticed during work. No evidence attached yet.
    Finding,
    /// Evidence attached. Shown nearby as a hint only.
    Observed,
    /// Reproduced by a different seat.
    Confirmed,
    /// Loads for every seat whose work touches what the claim is about.
    Established,
    /// Turned into a test, a gate or a role-card rule.
    Rule,
    /// Contradicted in use. Work that relied on it must be re-checked.
    Withdrawn,
}

impl Trust {
    /// Only confirmed claims and above may be pushed downstream as reliable.
    pub fn reliable(self) -> bool {
        matches!(self, Trust::Confirmed | Trust::Established | Trust::Rule)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub id: String,
    pub text: String,
    /// What the claim is about: components, interfaces, tools, process steps.
    pub about: Vec<String>,
    /// Pointers to a test run, a log or a commit.
    pub evidence: Vec<String>,
    pub trust: Trust,
    pub reported_by: String,
    pub confirmed_by: Option<String>,
    /// Seats that loaded this claim, so their work can be re-checked if the
    /// claim is withdrawn.
    pub loaded_by: Vec<String>,
    pub created_at: u64,
}

impl Claim {
    pub fn finding(text: &str, about: Vec<String>, reported_by: &str) -> Claim {
        Claim {
            id: ids::new_id("claim"),
            text: text.to_string(),
            about,
            evidence: Vec::new(),
            trust: Trust::Finding,
            reported_by: reported_by.to_string(),
            confirmed_by: None,
            loaded_by: Vec::new(),
            created_at: ids::now(),
        }
    }

    /// No claim enters the shared pool without evidence.
    pub fn observe(&mut self, evidence: &str) -> Result<()> {
        if evidence.trim().is_empty() {
            return Err(EngineError::Rule(
                "a claim needs evidence: a test run, a log or a commit".into(),
            ));
        }
        self.require(Trust::Finding, "observed")?;
        self.evidence.push(evidence.trim().to_string());
        self.trust = Trust::Observed;
        Ok(())
    }

    /// Confirmation must come from a different seat than the reporter.
    pub fn confirm(&mut self, seat: &str) -> Result<()> {
        self.require(Trust::Observed, "confirmed")?;
        if seat == self.reported_by {
            return Err(EngineError::Rule(
                "a claim must be confirmed by a different seat than the one that reported it"
                    .into(),
            ));
        }
        self.confirmed_by = Some(seat.to_string());
        self.trust = Trust::Confirmed;
        Ok(())
    }

    pub fn establish(&mut self) -> Result<()> {
        self.require(Trust::Confirmed, "established")?;
        self.trust = Trust::Established;
        Ok(())
    }

    pub fn make_rule(&mut self) -> Result<()> {
        self.require(Trust::Established, "made a rule")?;
        self.trust = Trust::Rule;
        Ok(())
    }

    /// A claim contradicted in use is withdrawn at any stage. Returns the
    /// seats whose work relied on it and must be re-checked.
    pub fn withdraw(&mut self) -> Vec<String> {
        self.trust = Trust::Withdrawn;
        self.loaded_by.clone()
    }

    pub fn record_load(&mut self, seat: &str) {
        if !self.loaded_by.iter().any(|s| s == seat) {
            self.loaded_by.push(seat.to_string());
        }
    }

    /// Whether this claim should load for work that touches `subjects`.
    /// Hints load too, labelled by their trust level; withdrawn claims and
    /// bare findings never load.
    pub fn loads_for(&self, subjects: &[String]) -> bool {
        self.trust >= Trust::Observed
            && self.trust != Trust::Withdrawn
            && self.about.iter().any(|a| subjects.contains(a))
    }

    fn require(&self, expected: Trust, action: &str) -> Result<()> {
        if self.trust == expected {
            Ok(())
        } else {
            Err(EngineError::Rule(format!(
                "a claim that is {:?} cannot be {action}",
                self.trust
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim() -> Claim {
        Claim::finding(
            "the parser rejects empty headers",
            vec!["parser".into()],
            "seat-dev",
        )
    }

    #[test]
    fn a_claim_climbs_the_ladder_one_step_at_a_time() {
        let mut c = claim();
        assert!(c.confirm("seat-verifier").is_err(), "needs evidence first");
        c.observe("test run 41").unwrap();
        c.confirm("seat-verifier").unwrap();
        c.establish().unwrap();
        c.make_rule().unwrap();
        assert_eq!(c.trust, Trust::Rule);
        assert!(c.trust.reliable());
    }

    #[test]
    fn evidence_is_required() {
        let mut c = claim();
        assert!(c.observe("  ").is_err());
        assert_eq!(c.trust, Trust::Finding);
    }

    #[test]
    fn the_reporter_cannot_confirm_its_own_claim() {
        let mut c = claim();
        c.observe("log 7").unwrap();
        assert!(c.confirm("seat-dev").is_err());
        assert_eq!(c.trust, Trust::Observed);
    }

    #[test]
    fn hints_are_not_reliable_but_still_load_for_related_work() {
        let mut c = claim();
        assert!(
            !c.loads_for(&["parser".into()]),
            "bare findings do not load"
        );
        c.observe("log 7").unwrap();
        assert!(!c.trust.reliable());
        assert!(c.loads_for(&["parser".into()]));
        assert!(!c.loads_for(&["network".into()]));
    }

    #[test]
    fn withdrawing_returns_the_seats_to_recheck() {
        let mut c = claim();
        c.observe("log 7").unwrap();
        c.record_load("seat-a");
        c.record_load("seat-b");
        c.record_load("seat-a");
        let recheck = c.withdraw();
        assert_eq!(recheck, ["seat-a", "seat-b"]);
        assert!(!c.loads_for(&["parser".into()]));
    }
}
