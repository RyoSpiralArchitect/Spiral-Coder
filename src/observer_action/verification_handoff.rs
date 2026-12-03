//! Propose the next native verification when the remaining checks and report
//! would consume every available Coder turn. The Coder may choose another action.
use crate::tui::agent::task_obligations::{pending_format_check, CoderTurn, TaskObligations};
use serde::Serialize;
use serde_json::json;

#[derive(Serialize)]
pub(super) struct Window<'a> {
    next_command: &'a str,
    pending_checks: usize,
    coder_work_slots: usize,
    report_slots: usize,
    check_shortfall: usize,
}

impl<'a> Window<'a> {
    pub(super) fn project(work: &'a TaskObligations, remaining: usize) -> Option<Self> {
        let floor = work.minimum_delivery.as_ref()?;
        let pending = &work.pending_exact_checks;
        if remaining > floor.minimum_coder_requests
            || work.coder_turn(remaining) != CoderTurn::Work
            || work.approval_barrier
            || !work.pending_recovery.is_empty()
            || work.required_diagnostic_read.is_some()
            || work.required_recheck.is_some()
            || work.report_repair.is_some()
            || !work.task_requirements.pending_baselines.is_empty()
            || !work.task_requirements.pending_artifact_paths.is_empty()
        {
            return None;
        }
        let coder_work_slots = remaining.checked_sub(1)?;
        Some(Self {
            next_command: pending_format_check(pending)
                .or_else(|| pending.first().map(String::as_str))?,
            pending_checks: pending.len(),
            coder_work_slots,
            report_slots: 1,
            check_shortfall: pending.len().saturating_sub(coder_work_slots),
        })
    }

    pub(super) fn coder_hint(&self, root: Option<&str>) -> String {
        let mut args = json!({"command": self.next_command});
        if let Some(root) = root {
            args["cwd"] = json!(root);
        }
        format!("\n[Native verification handoff]\n{} pending exact checks, {} Coder work slots, one reserved report slot. At this handoff the next candidate-root exec is {args}. Use it only while the current next-action contract still lists it as pending and permits work. Recalculate from the new obligations after each result. If you choose a different action, account for the checks it displaces. Carry any unexecuted checks into the report.", self.pending_checks, self.coder_work_slots)
    }
}
