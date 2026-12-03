//! Summarize the last native assist without replaying its patch or command.
use super::{disposition, read_lines, target, Disposition};
use crate::{
    tui::agent::{current_evidence::Freshness, evidence_packet::ActionEvidence},
    work_budget::{AssistReceipt, FirstNativeAction},
};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct RetainedMatch<'a> {
    call_id: &'a str,
    disposition: Disposition,
    succeeded: Option<bool>,
    freshness: &'a Freshness,
}

pub(crate) fn first_native_action(
    first: Option<&(String, String, String)>,
    actions: &[ActionEvidence],
    selected: Option<&str>,
) -> Option<FirstNativeAction> {
    let (a, later) = actions.split_first()?;
    // ToolCall notifications are emitted at dispatch. A governor can already
    // have refused an earlier native attempt before the first notification.
    let streamed = first.is_some_and(|(id, tool, args)| {
        *id == a.call_id
            && serde_json::from_str(args).is_ok_and(|args| a.matches_suggestion(tool, &args))
    });
    if a.call_id.is_empty()
        || a.call_id.len() > 240
        || a.tool.len() > 120
        || later.iter().any(|other| other.call_id == a.call_id)
        || (!streamed && selected != Some(a.call_id.as_str()))
    {
        return None;
    }
    Some(FirstNativeAction {
        call_id: a.call_id.clone(),
        tool: a.tool.clone(),
        target: target(&a.arguments).map(str::to_owned),
        disposition: disposition(a.executed, a.result.as_deref()),
        succeeded: a.succeeded,
        edit_outcome: a.edit_outcome,
    })
}

#[derive(Debug, Serialize)]
pub(crate) struct PreviousAssist<'a> {
    assist_id: u64,
    decision: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    decision_on_runtime_tool: Option<&'a str>,
    tool: Option<&'a str>,
    target: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_lines: Option<[u64; 2]>,
    exact_matching_calls: Option<usize>,
    suggestion_executed: Option<bool>,
    suggestion_succeeded: Option<bool>,
    latest_retained_match: Option<RetainedMatch<'a>>,
    first_native_action: Option<&'a FirstNativeAction>,
}

pub(crate) fn previous_assist<'a>(
    receipt: Option<&'a AssistReceipt>,
    actions: &'a [ActionEvidence],
) -> Option<PreviousAssist<'a>> {
    let receipt = receipt?;
    let suggested = receipt.suggestion_execution.as_ref();
    if suggested.is_none() && receipt.first_native_action.is_none() {
        return None;
    }
    let latest = suggested.and_then(|suggested| {
        actions
            .iter()
            .filter(|a| {
                suggested.matching_call_ids.contains(&a.call_id)
                && receipt.call_ids.contains(&a.call_id)
                && a.matches_suggestion(&suggested.tool, &suggested.arguments)
                && !(suggested.executed == Some(false) && a.executed == Some(true))
                // IDs are unique within a provider response, not a session.
                && actions.iter().filter(|row| row.call_id == a.call_id).take(2).count() == 1
            })
            .max_by_key(|a| a.result_step)
            .map(|a| RetainedMatch {
                call_id: &a.call_id,
                disposition: disposition(a.executed, a.result.as_deref()),
                succeeded: a.succeeded,
                freshness: &a.freshness,
            })
    });
    Some(PreviousAssist {
        assist_id: receipt.assist_id,
        decision: &receipt.decision,
        decision_on_runtime_tool: receipt
            .runtime_selected_execution
            .as_ref()
            .map(|r| r.tool.as_str()),
        tool: suggested.map(|s| s.tool.as_str()),
        target: suggested.and_then(|s| target(&s.arguments)),
        read_lines: suggested.and_then(|s| read_lines(&s.tool, &s.arguments)),
        exact_matching_calls: suggested.map(|s| s.matching_call_ids.len()),
        suggestion_executed: suggested.and_then(|s| s.executed),
        suggestion_succeeded: suggested.and_then(|s| s.succeeded),
        latest_retained_match: latest,
        first_native_action: receipt.first_native_action.as_ref(),
    })
}
