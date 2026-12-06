//! The V-shaped way of working as data: the levels, the side of the V each
//! sits on, what each is scoped to, and which level verifies which.
//!
//! The levels carry plain names and belong to no industry's standard. A
//! product that must meet one (automotive, medical) maps these levels onto
//! it in its own evidence; the way of working stays the same.

use serde::{Deserialize, Serialize};

/// One level of work in the organisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Process {
    Needs,
    SystemRequirements,
    SystemArchitecture,
    SystemIntegration,
    SystemTest,
    SoftwareRequirements,
    SoftwareArchitecture,
    Construction,
    UnitVerification,
    SoftwareIntegration,
    SoftwareTest,
    Planning,
    QualityAudit,
    Baselines,
    ProblemHandling,
    ChangeControl,
}

/// Where a level sits relative to the V.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// Define and build (left arm).
    Left,
    /// Verify (right arm).
    Right,
    /// Work that supports the V from beside it.
    Support,
}

/// What a level is scoped to. Features exist only at the system
/// requirements level and components only at the construction level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    Product,
    Feature,
    SoftwareSystem,
    Component,
}

impl Process {
    /// The eleven engineering levels, left arm top-down then right arm bottom-up.
    pub const V: [Process; 11] = [
        Process::Needs,
        Process::SystemRequirements,
        Process::SystemArchitecture,
        Process::SoftwareRequirements,
        Process::SoftwareArchitecture,
        Process::Construction,
        Process::UnitVerification,
        Process::SoftwareIntegration,
        Process::SoftwareTest,
        Process::SystemIntegration,
        Process::SystemTest,
    ];

    /// A short fixed name for files, links and the window. Never shown.
    pub fn key(self) -> &'static str {
        match self {
            Process::Needs => "needs",
            Process::SystemRequirements => "system-requirements",
            Process::SystemArchitecture => "system-architecture",
            Process::SystemIntegration => "system-integration",
            Process::SystemTest => "system-test",
            Process::SoftwareRequirements => "software-requirements",
            Process::SoftwareArchitecture => "software-architecture",
            Process::Construction => "construction",
            Process::UnitVerification => "unit-verification",
            Process::SoftwareIntegration => "software-integration",
            Process::SoftwareTest => "software-test",
            Process::Planning => "planning",
            Process::QualityAudit => "quality-audit",
            Process::Baselines => "baselines",
            Process::ProblemHandling => "problem-handling",
            Process::ChangeControl => "change-control",
        }
    }

    /// The name shown to the customer.
    pub fn title(self) -> &'static str {
        match self {
            Process::Needs => "Customer needs",
            Process::SystemRequirements => "System requirements",
            Process::SystemArchitecture => "System architecture",
            Process::SystemIntegration => "System integration",
            Process::SystemTest => "System test",
            Process::SoftwareRequirements => "Software requirements",
            Process::SoftwareArchitecture => "Software architecture",
            Process::Construction => "Design and code",
            Process::UnitVerification => "Unit verification",
            Process::SoftwareIntegration => "Software integration",
            Process::SoftwareTest => "Software test",
            Process::Planning => "Planning",
            Process::QualityAudit => "Quality audit",
            Process::Baselines => "Baselines",
            Process::ProblemHandling => "Problem handling",
            Process::ChangeControl => "Change requests",
        }
    }

    pub fn side(self) -> Side {
        match self {
            Process::Needs
            | Process::SystemRequirements
            | Process::SystemArchitecture
            | Process::SoftwareRequirements
            | Process::SoftwareArchitecture
            | Process::Construction => Side::Left,
            Process::UnitVerification
            | Process::SoftwareIntegration
            | Process::SoftwareTest
            | Process::SystemIntegration
            | Process::SystemTest => Side::Right,
            Process::Planning
            | Process::QualityAudit
            | Process::Baselines
            | Process::ProblemHandling
            | Process::ChangeControl => Side::Support,
        }
    }

    pub fn scope(self) -> Scope {
        match self {
            Process::SystemRequirements | Process::SystemTest => Scope::Feature,
            Process::SoftwareRequirements
            | Process::SoftwareArchitecture
            | Process::SoftwareIntegration
            | Process::SoftwareTest => Scope::SoftwareSystem,
            Process::Construction | Process::UnitVerification => Scope::Component,
            _ => Scope::Product,
        }
    }

    /// The right-side level that verifies this left-side level. Customer
    /// needs are verified by the customer's own acceptance, which is not an
    /// agent's work, so that returns `None`.
    pub fn verified_by(self) -> Option<Process> {
        match self {
            Process::SystemRequirements => Some(Process::SystemTest),
            Process::SystemArchitecture => Some(Process::SystemIntegration),
            Process::SoftwareRequirements => Some(Process::SoftwareTest),
            Process::SoftwareArchitecture => Some(Process::SoftwareIntegration),
            Process::Construction => Some(Process::UnitVerification),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_left_level_below_customer_needs_has_a_verifier_on_the_right() {
        for p in Process::V {
            if p.side() == Side::Left && p != Process::Needs {
                let v = p.verified_by().expect("a left level must be verified");
                assert_eq!(v.side(), Side::Right);
                assert_eq!(v.scope(), p.scope(), "{} and {}", p.key(), v.key());
            }
        }
    }

    #[test]
    fn features_and_components_sit_at_the_right_levels() {
        assert_eq!(Process::SystemRequirements.scope(), Scope::Feature);
        assert_eq!(Process::SystemTest.scope(), Scope::Feature);
        assert_eq!(Process::Construction.scope(), Scope::Component);
        assert_eq!(Process::UnitVerification.scope(), Scope::Component);
    }

    #[test]
    fn keys_are_unique_and_names_carry_no_standards_codes() {
        let mut keys: Vec<&str> = Process::V.iter().map(|p| p.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Process::V.len());
        for p in Process::V {
            assert!(
                !p.title().contains('.') && !p.title().chars().any(|c| c.is_ascii_digit()),
                "{}",
                p.title()
            );
        }
    }
}
