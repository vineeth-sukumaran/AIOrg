//! Change requests and work packages.
//!
//! Every new feature, upgrade or bug enters as a change request. Impact
//! analysis turns it into work packages, one per affected component.

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::ids;
use crate::lifecycle::Process;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Urgency {
    /// Takes the next free slot. Never interrupts a running session.
    Immediate,
    Backlog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeStatus {
    New,
    Planned,
    Done,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeRequest {
    pub id: String,
    pub text: String,
    pub urgency: Urgency,
    pub status: ChangeStatus,
    pub created_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkStatus {
    Queued,
    Running,
    /// The right-side seat is checking the result.
    Verifying,
    Merged,
    Failed,
}

impl WorkStatus {
    /// Whether a package may move from this status to `to`.
    pub fn can_move_to(self, to: WorkStatus) -> bool {
        use WorkStatus::*;
        matches!(
            (self, to),
            (Queued, Running)
                | (Running, Verifying)
                | (Running, Failed)
                | (Verifying, Merged)
                | (Verifying, Queued)
                | (Verifying, Failed)
                | (Failed, Queued)
        )
    }

    /// Counts against a component's limit on work in progress.
    pub fn in_progress(self) -> bool {
        matches!(self, WorkStatus::Running | WorkStatus::Verifying)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkPackage {
    pub id: String,
    pub title: String,
    /// The component this package changes. Packages on the same component
    /// queue; packages on different components run in parallel.
    pub component: String,
    pub process: Process,
    pub status: WorkStatus,
    pub change_request: Option<String>,
    /// Ids of the requirements this package implements. One package can
    /// carry requirements from several features.
    pub trace: Vec<String>,
    pub seat: Option<String>,
    pub attempts: u32,
    pub created_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Backlog {
    pub change_requests: Vec<ChangeRequest>,
    pub work_packages: Vec<WorkPackage>,
}

impl Backlog {
    pub fn add_change_request(&mut self, text: &str, urgency: Urgency) -> Result<&ChangeRequest> {
        let text = text.trim();
        if text.is_empty() {
            return Err(EngineError::Rule(
                "a change request needs a description".into(),
            ));
        }
        self.change_requests.push(ChangeRequest {
            id: ids::new_id("cr"),
            text: text.to_string(),
            urgency,
            status: ChangeStatus::New,
            created_at: ids::now(),
        });
        Ok(self.change_requests.last().expect("just pushed"))
    }

    /// The next change request to plan: immediate ones first, then oldest.
    pub fn next_change_request(&self) -> Option<&ChangeRequest> {
        self.change_requests
            .iter()
            .filter(|c| c.status == ChangeStatus::New)
            .min_by_key(|c| (c.urgency != Urgency::Immediate, c.created_at))
    }

    pub fn add_work_package(
        &mut self,
        title: &str,
        component: &str,
        process: Process,
        change_request: Option<&str>,
        trace: Vec<String>,
    ) -> &WorkPackage {
        self.work_packages.push(WorkPackage {
            id: ids::new_id("wp"),
            title: title.to_string(),
            component: component.to_string(),
            process,
            status: WorkStatus::Queued,
            change_request: change_request.map(str::to_string),
            trace,
            seat: None,
            attempts: 0,
            created_at: ids::now(),
        });
        self.work_packages.last().expect("just pushed")
    }

    /// Move a work package to a new status, enforcing the allowed moves.
    pub fn move_work_package(&mut self, id: &str, to: WorkStatus) -> Result<()> {
        let wp = self
            .work_packages
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| EngineError::NotFound(format!("work package {id}")))?;
        if !wp.status.can_move_to(to) {
            return Err(EngineError::Rule(format!(
                "a work package cannot go from {:?} to {:?}",
                wp.status, to
            )));
        }
        if to == WorkStatus::Running {
            wp.attempts += 1;
        }
        wp.status = to;
        Ok(())
    }

    pub fn count(&self, status: WorkStatus) -> usize {
        self.work_packages
            .iter()
            .filter(|w| w.status == status)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immediate_requests_jump_the_queue() {
        let mut b = Backlog::default();
        b.add_change_request("add export", Urgency::Backlog)
            .unwrap();
        b.add_change_request("fix crash", Urgency::Immediate)
            .unwrap();
        assert_eq!(b.next_change_request().unwrap().text, "fix crash");
    }

    #[test]
    fn empty_requests_are_refused() {
        let mut b = Backlog::default();
        assert!(b.add_change_request("   ", Urgency::Backlog).is_err());
    }

    #[test]
    fn work_packages_follow_the_allowed_moves() {
        let mut b = Backlog::default();
        let id = b
            .add_work_package(
                "parse header",
                "parser",
                Process::Construction,
                None,
                vec![],
            )
            .id
            .clone();
        assert!(b.move_work_package(&id, WorkStatus::Merged).is_err());
        b.move_work_package(&id, WorkStatus::Running).unwrap();
        b.move_work_package(&id, WorkStatus::Verifying).unwrap();
        // Verification can send it back for rework.
        b.move_work_package(&id, WorkStatus::Queued).unwrap();
        b.move_work_package(&id, WorkStatus::Running).unwrap();
        b.move_work_package(&id, WorkStatus::Verifying).unwrap();
        b.move_work_package(&id, WorkStatus::Merged).unwrap();
        let wp = &b.work_packages[0];
        assert_eq!(wp.attempts, 2);
        assert_eq!(b.count(WorkStatus::Merged), 1);
    }
}
