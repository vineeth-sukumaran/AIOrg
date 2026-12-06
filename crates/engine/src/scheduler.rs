//! Chooses which queued work packages may start next.
//!
//! Rules from the working method:
//! - work on the same component queues, different components run in parallel;
//! - each component has a limit on work in progress;
//! - packages from immediate change requests go first, then oldest first.

use std::collections::HashMap;

use crate::work::{Backlog, Urgency, WorkStatus};

/// Returns the ids of the queued work packages that may start now, in the
/// order they should start. `slots` is how many sessions may be started in
/// total (decided by the budget), and `wip_limit` is the limit per component.
pub fn next_to_start(backlog: &Backlog, wip_limit: usize, slots: usize) -> Vec<String> {
    if wip_limit == 0 || slots == 0 {
        return Vec::new();
    }

    let mut in_progress: HashMap<&str, usize> = HashMap::new();
    for wp in &backlog.work_packages {
        if wp.status.in_progress() {
            *in_progress.entry(wp.component.as_str()).or_default() += 1;
        }
    }

    let urgent = |cr: &Option<String>| -> bool {
        cr.as_ref().is_some_and(|id| {
            backlog
                .change_requests
                .iter()
                .any(|c| &c.id == id && c.urgency == Urgency::Immediate)
        })
    };

    let mut queued: Vec<_> = backlog
        .work_packages
        .iter()
        .filter(|w| w.status == WorkStatus::Queued)
        .collect();
    queued.sort_by_key(|w| (!urgent(&w.change_request), w.created_at, w.id.clone()));

    let mut chosen = Vec::new();
    for wp in queued {
        if chosen.len() >= slots {
            break;
        }
        let used = in_progress.entry(wp.component.as_str()).or_default();
        if *used < wip_limit {
            *used += 1;
            chosen.push(wp.id.clone());
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::Process;

    fn backlog() -> Backlog {
        let mut b = Backlog::default();
        b.add_work_package("a1", "alpha", Process::Construction, None, vec![]);
        b.add_work_package("a2", "alpha", Process::Construction, None, vec![]);
        b.add_work_package("b1", "beta", Process::Construction, None, vec![]);
        b
    }

    fn titles(b: &Backlog, ids: &[String]) -> Vec<String> {
        ids.iter()
            .map(|id| {
                b.work_packages
                    .iter()
                    .find(|w| &w.id == id)
                    .unwrap()
                    .title
                    .clone()
            })
            .collect()
    }

    #[test]
    fn same_component_queues_and_different_components_run_in_parallel() {
        let b = backlog();
        let ids = next_to_start(&b, 1, 10);
        assert_eq!(titles(&b, &ids), ["a1", "b1"]);
    }

    #[test]
    fn running_work_counts_against_the_component_limit() {
        let mut b = backlog();
        let a1 = b.work_packages[0].id.clone();
        b.move_work_package(&a1, WorkStatus::Running).unwrap();
        let ids = next_to_start(&b, 1, 10);
        assert_eq!(titles(&b, &ids), ["b1"]);
    }

    #[test]
    fn slots_cap_how_many_start() {
        let b = backlog();
        assert_eq!(next_to_start(&b, 1, 1).len(), 1);
        assert!(next_to_start(&b, 1, 0).is_empty());
    }

    #[test]
    fn packages_from_immediate_requests_start_first() {
        let mut b = backlog();
        let cr = b
            .add_change_request("fix crash", Urgency::Immediate)
            .unwrap()
            .id
            .clone();
        b.add_work_package("c1", "gamma", Process::Construction, Some(&cr), vec![]);
        let ids = next_to_start(&b, 1, 1);
        assert_eq!(titles(&b, &ids), ["c1"]);
    }
}
