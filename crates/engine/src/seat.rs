//! Seats: one role on one scope. A seat persists; the model run inside it
//! starts fresh for every work package.

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::ids;
use crate::lifecycle::Process;
use crate::tools::ToolId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    ProductOwner,
    FeatureOwner,
    SystemArchitect,
    SoftwareArchitect,
    Developer,
    Verifier,
    SoftwareIntegrationTester,
    SoftwareTester,
    SystemIntegrationTester,
    FeatureTester,
    Auditor,
}

impl Role {
    pub const ALL: [Role; 11] = [
        Role::ProductOwner,
        Role::FeatureOwner,
        Role::SystemArchitect,
        Role::SoftwareArchitect,
        Role::Developer,
        Role::Verifier,
        Role::SoftwareIntegrationTester,
        Role::SoftwareTester,
        Role::SystemIntegrationTester,
        Role::FeatureTester,
        Role::Auditor,
    ];

    /// The role that performs a process, if an agent role does.
    pub fn for_process(process: Process) -> Option<Role> {
        Role::ALL
            .into_iter()
            .find(|r| r.processes().contains(&process))
    }

    pub fn title(self) -> &'static str {
        match self {
            Role::ProductOwner => "Product owner",
            Role::FeatureOwner => "Feature owner",
            Role::SystemArchitect => "System architect",
            Role::SoftwareArchitect => "Software architect",
            Role::Developer => "Developer",
            Role::Verifier => "Verifier",
            Role::SoftwareIntegrationTester => "Software integration tester",
            Role::SoftwareTester => "Software tester",
            Role::SystemIntegrationTester => "System integration tester",
            Role::FeatureTester => "Feature tester",
            Role::Auditor => "Audit agent",
        }
    }

    /// The levels of work this role performs.
    pub fn processes(self) -> &'static [Process] {
        match self {
            Role::ProductOwner => &[Process::Needs, Process::Planning, Process::ChangeControl],
            Role::FeatureOwner => &[Process::SystemRequirements],
            Role::SystemArchitect => &[Process::SystemArchitecture],
            Role::SoftwareArchitect => {
                &[Process::SoftwareRequirements, Process::SoftwareArchitecture]
            }
            Role::Developer => &[Process::Construction],
            Role::Verifier => &[Process::UnitVerification],
            Role::SoftwareIntegrationTester => &[Process::SoftwareIntegration],
            Role::SoftwareTester => &[Process::SoftwareTest],
            Role::SystemIntegrationTester => &[Process::SystemIntegration],
            Role::FeatureTester => &[Process::SystemTest],
            Role::Auditor => &[Process::QualityAudit],
        }
    }

    /// Standing roles stay on frontier models and are never retired.
    pub fn standing(self) -> bool {
        matches!(
            self,
            Role::ProductOwner | Role::SystemArchitect | Role::SoftwareArchitect
        )
    }

    /// The role that recruits this one. `None` means the customer appoints
    /// it (the product owner) or the engine starts it (the audit agent).
    pub fn recruited_by(self) -> Option<Role> {
        match self {
            Role::ProductOwner | Role::Auditor => None,
            Role::FeatureOwner | Role::SystemArchitect => Some(Role::ProductOwner),
            Role::SoftwareArchitect | Role::SystemIntegrationTester => Some(Role::SystemArchitect),
            Role::FeatureTester => Some(Role::FeatureOwner),
            Role::Developer
            | Role::Verifier
            | Role::SoftwareIntegrationTester
            | Role::SoftwareTester => Some(Role::SoftwareArchitect),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatState {
    Active,
    /// No work at the moment. The seat keeps its journal and reopens when
    /// its scope is touched again.
    Dormant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seat {
    pub id: String,
    pub role: Role,
    /// What the seat works on: the product, a feature, a software system or
    /// a component, by name.
    pub scope: String,
    pub state: SeatState,
    pub tool: Option<ToolId>,
    pub model: Option<String>,
    /// The seat that recruited this one.
    pub upstream: Option<String>,
    pub created_at: u64,
}

/// All seats of one product's organisation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Org {
    pub seats: Vec<Seat>,
}

impl Org {
    pub fn seat(&self, id: &str) -> Option<&Seat> {
        self.seats.iter().find(|s| s.id == id)
    }

    pub fn product_owner(&self) -> Option<&Seat> {
        self.seats.iter().find(|s| s.role == Role::ProductOwner)
    }

    /// The customer appoints the product owner. This is the only seat the
    /// customer appoints. Calling it again changes the tool and model.
    pub fn appoint_product_owner(&mut self, tool: ToolId, model: Option<String>) -> &Seat {
        if let Some(i) = self.seats.iter().position(|s| s.role == Role::ProductOwner) {
            let s = &mut self.seats[i];
            s.tool = Some(tool);
            s.model = model;
            s.state = SeatState::Active;
            return &self.seats[i];
        }
        self.seats.push(Seat {
            id: ids::new_id("seat"),
            role: Role::ProductOwner,
            scope: "product".to_string(),
            state: SeatState::Active,
            tool: Some(tool),
            model,
            upstream: None,
            created_at: ids::now(),
        });
        self.seats.last().expect("just pushed")
    }

    /// An upstream seat recruits a downstream seat. If a seat for the same
    /// role and scope already exists, it is woken instead of duplicated.
    pub fn recruit(&mut self, recruiter_id: &str, role: Role, scope: &str) -> Result<&Seat> {
        let recruiter = self
            .seat(recruiter_id)
            .ok_or_else(|| EngineError::NotFound(format!("seat {recruiter_id}")))?;
        let required = role.recruited_by().ok_or_else(|| {
            EngineError::Rule(format!("{} is not recruited by another seat", role.title()))
        })?;
        if recruiter.role != required {
            return Err(EngineError::Rule(format!(
                "{} is recruited by the {}, not by the {}",
                role.title(),
                required.title().to_lowercase(),
                recruiter.role.title().to_lowercase()
            )));
        }
        if let Some(i) = self
            .seats
            .iter()
            .position(|s| s.role == role && s.scope == scope)
        {
            self.seats[i].state = SeatState::Active;
            return Ok(&self.seats[i]);
        }
        self.seats.push(Seat {
            id: ids::new_id("seat"),
            role,
            scope: scope.to_string(),
            state: SeatState::Active,
            tool: None,
            model: None,
            upstream: Some(recruiter_id.to_string()),
            created_at: ids::now(),
        });
        Ok(self.seats.last().expect("just pushed"))
    }

    /// Put a seat to sleep. Standing seats cannot go dormant.
    pub fn set_dormant(&mut self, id: &str) -> Result<()> {
        let seat = self
            .seats
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| EngineError::NotFound(format!("seat {id}")))?;
        if seat.role.standing() {
            return Err(EngineError::Rule(format!(
                "the {} is a standing seat",
                seat.role.title().to_lowercase()
            )));
        }
        seat.state = SeatState::Dormant;
        Ok(())
    }

    pub fn active_count(&self) -> usize {
        self.seats
            .iter()
            .filter(|s| s.state == SeatState::Active)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn org_with_po() -> (Org, String) {
        let mut org = Org::default();
        let id = org
            .appoint_product_owner(ToolId::ClaudeCode, Some("frontier".into()))
            .id
            .clone();
        (org, id)
    }

    #[test]
    fn customer_appoints_only_the_product_owner() {
        let (mut org, po) = org_with_po();
        assert_eq!(org.seats.len(), 1);
        // Appointing again changes the model, not the number of seats.
        org.appoint_product_owner(ToolId::Codex, None);
        assert_eq!(org.seats.len(), 1);
        assert_eq!(org.seat(&po).unwrap().tool, Some(ToolId::Codex));
    }

    #[test]
    fn upstream_recruits_downstream() {
        let (mut org, po) = org_with_po();
        let architect = org
            .recruit(&po, Role::SystemArchitect, "product")
            .unwrap()
            .id
            .clone();
        let sw = org
            .recruit(&architect, Role::SoftwareArchitect, "core")
            .unwrap()
            .id
            .clone();
        let dev = org.recruit(&sw, Role::Developer, "parser").unwrap();
        assert_eq!(dev.upstream.as_deref(), Some(sw.as_str()));
    }

    #[test]
    fn a_seat_cannot_recruit_outside_its_line() {
        let (mut org, po) = org_with_po();
        let err = org.recruit(&po, Role::Developer, "parser").unwrap_err();
        assert!(err.to_string().contains("software architect"));
    }

    #[test]
    fn recruiting_the_same_role_and_scope_reopens_the_seat() {
        let (mut org, po) = org_with_po();
        let first = org
            .recruit(&po, Role::FeatureOwner, "login")
            .unwrap()
            .id
            .clone();
        org.set_dormant(&first).unwrap();
        let again = org
            .recruit(&po, Role::FeatureOwner, "login")
            .unwrap()
            .clone();
        assert_eq!(again.id, first);
        assert_eq!(again.state, SeatState::Active);
        assert_eq!(org.seats.len(), 2);
    }

    #[test]
    fn standing_seats_do_not_go_dormant() {
        let (mut org, po) = org_with_po();
        assert!(org.set_dormant(&po).is_err());
    }

    #[test]
    fn every_role_maps_to_at_least_one_process() {
        for role in Role::ALL {
            assert!(!role.processes().is_empty());
        }
    }

    #[test]
    fn every_engineering_process_has_exactly_one_role() {
        for process in Process::V {
            let owners = Role::ALL
                .into_iter()
                .filter(|r| r.processes().contains(&process))
                .count();
            assert_eq!(owners, 1, "{}", process.key());
        }
        assert_eq!(
            Role::for_process(Process::UnitVerification),
            Some(Role::Verifier)
        );
    }
}
