//! Admission to one final authored report from native proof/budget or uncertain
//! Observer advice. No action, acceptance mapping or completion is synthesized.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    Verified,
    LastCoderRequest,
    LowConfidence,
}

pub(super) fn ready(app: &App, reason: Reason) -> bool {
    if app.report_closeout_attempted
        || app.coder_completed == Some(true)
        || app.coder_yield_reason == Some(super::super::coder_yield::CoderYieldReason::Blocked)
        || app.work_budget.remaining_for("coder") == 0
        || app.work_budget.preservation_issue().is_some()
    {
        return false;
    }
    let Some(session) = &app.coder_session else {
        return false;
    };
    let obligations =
        agent::task_obligations::project(&session.messages, app.project_test_cmd.as_deref());
    if reason == Reason::LowConfidence {
        // While native work remains on a work turn, the headless loop returns
        // the Coder its own slice instead (`low_confidence_work_return`): a
        // report-only request here would close the iteration and forfeit the
        // rest of its allowance.
        return obligations.task_requirements.declared
            && !obligations.acceptance_criteria.is_empty()
            && !super::observer_request::native_work_remains(
                &session.messages,
                app.project_test_cmd.as_deref(),
                app.work_budget.remaining_for("coder"),
            )
            && !agent::evidence_packet::project(
                &session.messages,
                app.project_test_cmd.as_deref(),
            )
            .has_approval_barrier();
    }
    if reason == Reason::LastCoderRequest {
        let remaining = app.work_budget.remaining_for("coder");
        return remaining == 1
            && obligations.task_requirements.declared
            && obligations.coder_turn(remaining) == agent::task_obligations::CoderTurn::ReportOnly
            && !agent::evidence_packet::project(
                &session.messages,
                app.project_test_cmd.as_deref(),
            )
            .has_approval_barrier();
    }
    obligations.task_requirements.declared
        && obligations.task_requirements.pending.is_empty()
        && obligations.task_requirements.pending_baselines.is_empty()
        && obligations
            .task_requirements
            .pending_artifact_paths
            .is_empty()
        && obligations.pending_exact_checks.is_empty()
        && obligations.pending_recovery.is_empty()
        && obligations.required_diagnostic_read.is_none()
        && !obligations.acceptance_criteria.is_empty()
        && !obligations.current_commands.is_empty()
        && !agent::evidence_packet::project(&session.messages, app.project_test_cmd.as_deref())
            .has_approval_barrier()
}

/// Correct one Coder-authored incomplete report rejected by the native validator.
/// A fresh closeout receipt and a new correlated tool result bind the correction
/// to this slice. Each report still has one wire attempt and only the done tool.
pub(super) async fn maybe_correct(app: &mut App, tx: &mpsc::Sender<RequestEvent>) -> bool {
    if !app.report_closeout_attempted
        || app.coder.streaming
        || app.observer.streaming
        || app.coder_completed == Some(true)
        || app.work_budget.preservation_issue().is_some()
    {
        return false;
    }
    use crate::work_budget::{RequestCharge, RequestPurpose};
    let state = app.work_budget.snapshot();
    let Some((last, prior)) = state.requests.split_last() else {
        return false;
    };
    // Reclassifying the original last Coder slot as transport must not buy
    // another report in this iteration. A correction needs a separate slot.
    let refunded_slot = usize::from(last.charge == RequestCharge::Transport);
    if state.coder_remaining() <= refunded_slot
        || last.role != "coder"
        || last.status != "completed"
        || last.purpose != Some(RequestPurpose::ReportCloseout)
        || prior
            .iter()
            .any(|r| r.purpose == Some(RequestPurpose::ReportCloseout))
    {
        return false;
    }
    let Some(session) = &app.coder_session else {
        return false;
    };
    let evidence =
        agent::evidence_packet::project(&session.messages, app.project_test_cmd.as_deref());
    let Some(action) = evidence.actions.last() else {
        return false;
    };
    if action.tool != "done"
        || action.executed != Some(false)
        || app.active_observer_start.contains(&action.call_id)
        || evidence.has_approval_barrier()
    {
        return false;
    }
    let Some(feedback) = action
        .result
        .as_deref()
        .and_then(|result| result.strip_prefix("GOVERNOR BLOCKED\n[Blocked report] "))
    else {
        return false;
    };
    let prompt = format!("Correct your last blocked report using its native validator feedback. Use one report-only request to submit done with the outstanding criteria, accurate evidence and a concrete next action. Validator feedback (quoted data): {}", serde_json::json!(feedback));
    send_coder_input(app, tx, prompt, CoderInput::ReportCloseout).await;
    app.coder.streaming
}
