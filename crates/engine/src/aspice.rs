//! The ASPICE V-model as data: processes, the side of the V each sits on,
//! what each is scoped to, and which process verifies which.

use serde::{Deserialize, Serialize};

/// An ASPICE process used by the organisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Process {
    Sys1,
    Sys2,
    Sys3,
    Sys4,
    Sys5,
    Swe1,
    Swe2,
    Swe3,
    Swe4,
    Swe5,
    Swe6,
    Man3,
    Sup1,
    Sup8,
    Sup9,
    Sup10,
}

/// Where a process sits relative to the V.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// Define and build (left arm).
    Left,
    /// Verify (right arm).
    Right,
    /// Supporting and management processes beside the V.
    Support,
}

/// What a process is scoped to. Features exist only at the system
/// requirements level and components only at the unit level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    Product,
    Feature,
    SoftwareSystem,
    Component,
}

impl Process {
    /// The eleven engineering processes, left arm top-down then right arm bottom-up.
    pub const V: [Process; 11] = [
        Process::Sys1,
        Process::Sys2,
        Process::Sys3,
        Process::Swe1,
        Process::Swe2,
        Process::Swe3,
        Process::Swe4,
        Process::Swe5,
        Process::Swe6,
        Process::Sys4,
        Process::Sys5,
    ];

    /// The ASPICE identifier, for example `SWE.3`.
    pub fn id(self) -> &'static str {
        match self {
            Process::Sys1 => "SYS.1",
            Process::Sys2 => "SYS.2",
            Process::Sys3 => "SYS.3",
            Process::Sys4 => "SYS.4",
            Process::Sys5 => "SYS.5",
            Process::Swe1 => "SWE.1",
            Process::Swe2 => "SWE.2",
            Process::Swe3 => "SWE.3",
            Process::Swe4 => "SWE.4",
            Process::Swe5 => "SWE.5",
            Process::Swe6 => "SWE.6",
            Process::Man3 => "MAN.3",
            Process::Sup1 => "SUP.1",
            Process::Sup8 => "SUP.8",
            Process::Sup9 => "SUP.9",
            Process::Sup10 => "SUP.10",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Process::Sys1 => "Requirements elicitation",
            Process::Sys2 => "System requirements",
            Process::Sys3 => "System architecture",
            Process::Sys4 => "System integration",
            Process::Sys5 => "System test",
            Process::Swe1 => "Software requirements",
            Process::Swe2 => "Software architecture",
            Process::Swe3 => "Detailed design and units",
            Process::Swe4 => "Unit verification",
            Process::Swe5 => "Software integration",
            Process::Swe6 => "Software test",
            Process::Man3 => "Project management",
            Process::Sup1 => "Quality assurance",
            Process::Sup8 => "Configuration management",
            Process::Sup9 => "Problem resolution",
            Process::Sup10 => "Change request management",
        }
    }

    pub fn side(self) -> Side {
        match self {
            Process::Sys1
            | Process::Sys2
            | Process::Sys3
            | Process::Swe1
            | Process::Swe2
            | Process::Swe3 => Side::Left,
            Process::Swe4 | Process::Swe5 | Process::Swe6 | Process::Sys4 | Process::Sys5 => {
                Side::Right
            }
            Process::Man3 | Process::Sup1 | Process::Sup8 | Process::Sup9 | Process::Sup10 => {
                Side::Support
            }
        }
    }

    pub fn scope(self) -> Scope {
        match self {
            Process::Sys2 | Process::Sys5 => Scope::Feature,
            Process::Swe1 | Process::Swe2 | Process::Swe5 | Process::Swe6 => Scope::SoftwareSystem,
            Process::Swe3 | Process::Swe4 => Scope::Component,
            _ => Scope::Product,
        }
    }

    /// The right-side process that verifies this left-side process.
    /// `SYS.1` is verified by customer acceptance, which is not an agent
    /// process, so it returns `None`.
    pub fn verified_by(self) -> Option<Process> {
        match self {
            Process::Sys2 => Some(Process::Sys5),
            Process::Sys3 => Some(Process::Sys4),
            Process::Swe1 => Some(Process::Swe6),
            Process::Swe2 => Some(Process::Swe5),
            Process::Swe3 => Some(Process::Swe4),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_left_process_below_sys1_has_a_verifier_on_the_right() {
        for p in Process::V {
            if p.side() == Side::Left && p != Process::Sys1 {
                let v = p.verified_by().expect("left process must be verified");
                assert_eq!(v.side(), Side::Right);
                assert_eq!(v.scope(), p.scope(), "{} and {}", p.id(), v.id());
            }
        }
    }

    #[test]
    fn features_and_components_sit_at_the_right_levels() {
        assert_eq!(Process::Sys2.scope(), Scope::Feature);
        assert_eq!(Process::Sys5.scope(), Scope::Feature);
        assert_eq!(Process::Swe3.scope(), Scope::Component);
        assert_eq!(Process::Swe4.scope(), Scope::Component);
    }

    #[test]
    fn ids_follow_aspice_naming() {
        assert_eq!(Process::Sup10.id(), "SUP.10");
        assert_eq!(Process::Swe3.id(), "SWE.3");
    }
}
