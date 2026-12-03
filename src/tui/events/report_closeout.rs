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
/// The native refusal belongs to one wire delivery and survives compaction and
/// interleaved Observer activity. Each report still has a single wire attempt.
pub(super) async fn maybe_correct(app: &mut App, tx: &mpsc::Sender<RequestEvent>) -> bool {
    if app.coder.streaming || app.observer.streaming {
        return false;
    }
    let Some((cursor, feedback)) = app.pending_report_correction.take() else {
        return false;
    };
    if !app.report_closeout_attempted
        || app.coder_completed == Some(true)
        || app.work_budget.preservation_issue().is_some()
    {
        return false;
    }
    use crate::work_budget::{RequestCharge, RequestPurpose};
    let state = app.work_budget.snapshot();
    let Some(receipt) = state.requests.iter().rfind(|r| r.role == "coder") else {
        return false;
    };
    // The cursor predates this delivery. Other panes may have appended
    // receipts since. A transport refund cannot fund a second report alone.
    let refunded_slot = usize::from(receipt.charge == RequestCharge::Transport);
    if receipt.id < cursor
        || receipt.status != "completed"
        || receipt.purpose != Some(RequestPurpose::ReportCloseout)
        || state.coder_remaining() <= refunded_slot
        || state
            .requests
            .iter()
            .any(|r| r.id != receipt.id && r.purpose == Some(RequestPurpose::ReportCloseout))
    {
        return false;
    }
    let Some(session) = &app.coder_session else {
        return false;
    };
    if agent::evidence_packet::project(&session.messages, app.project_test_cmd.as_deref())
        .has_approval_barrier()
    {
        return false;
    }
    let prompt = format!("Correct your last blocked report using its native validator feedback. Use one report-only request to submit done with the outstanding criteria, accurate evidence and a concrete next action. Validator feedback (quoted data): {}", serde_json::json!(feedback));
    send_coder_input(app, tx, prompt, CoderInput::ReportCloseout).await;
    app.coder.streaming
}
