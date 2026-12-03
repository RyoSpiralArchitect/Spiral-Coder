//! Record the delivered advice independently of its optional response contract.
use super::super::{agent, suggestion, App, Role};

/// The filtered accounting list can omit a reused old ID. Attribute a first
/// action only if the retained prefix accounts for the whole start boundary.
fn bound_first_action(
    env: &suggestion::ObserverSuggestionEnvelope,
    messages: &[serde_json::Value],
    all: &[agent::evidence_packet::ActionEvidence],
    prior: &std::collections::BTreeSet<String>,
    first_tool: Option<&(String, String, String)>,
    selected_id: Option<&str>,
) -> Option<crate::work_budget::FirstNativeAction> {
    let (before, after) = all.split_at_checked(prior.len())?;
    if !before
        .iter()
        .map(|a| &a.call_id)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .eq(prior.iter())
        || after.iter().any(|a| prior.contains(&a.call_id))
    {
        return None;
    }
    let first = after.first()?;
    let task = crate::task_origin::current_task_messages(messages);
    if task
        .iter()
        .filter(|row| row["role"] == "tool" && row["tool_call_id"] == first.call_id)
        .take(2)
        .count()
        != 1
    {
        return None;
    }
    let selected = task.iter().find_map(|row| {
        let stamp = row.get("observer_dispatch")?;
        let [call] = row["tool_calls"].as_array()?.as_slice() else {
            return None;
        };
        let offer = suggestion::primary_suggestion(env)?;
        (row["role"] == "assistant"
            && call["id"] == first.call_id
            && call["function"]["name"] == first.tool
            && stamp["selected_call_id"] == first.call_id
            && stamp["selected_tool"] == first.tool
            && stamp["source"] == env.action_source()
            && first.matches_suggestion(offer.suggested_tool.as_deref()?, &offer.suggested_args))
        .then_some(first.call_id.as_str())
    });
    // If the selected attempt was pruned, the first remaining read may still
    // match the first dispatch notification. Its position is unconfirmed.
    if selected_id.is_some() && selected != selected_id {
        return None;
    }
    crate::observer_action::intervention::first_native_action(first_tool, after, selected)
}

fn tool_call_matches_observer_suggestion(
    call_name: &str,
    call_args_json: &str,
    primary: &suggestion::ObserverSuggestion,
) -> bool {
    let Some(tool) = primary.suggested_tool.as_deref() else {
        return false;
    };
    if tool != call_name {
        return false;
    }
    let expected = match primary.suggested_args.as_object() {
        Some(obj) if !obj.is_empty() => obj,
        _ => return true,
    };
    let parsed = serde_json::from_str::<serde_json::Value>(call_args_json).ok();
    let Some(actual) = parsed.as_ref().and_then(|v| v.as_object()) else {
        return false;
    };
    expected
        .iter()
        .all(|(key, value)| actual.get(key) == Some(value))
}

pub(in crate::tui::events) fn finish(app: &mut App) {
    let first_tool = app.active_observer_first_tool.take();
    let selected_id = app.active_observer_selected_id.take();
    let assist_id = app
        .active_assist_id
        .take()
        .unwrap_or(app.observer_generation);
    let Some(env) = app.active_observer_advice.take() else {
        return;
    };
    let explicit = if env.response_contract.required {
        app.coder
            .messages
            .iter()
            .rev()
            .find(|m| {
                matches!(m.role, Role::Assistant) && m.complete && !m.content.trim().is_empty()
            })
            .and_then(|m| suggestion::explicit_response_decision(&m.content))
    } else {
        None
    };
    let inferred = match (suggestion::primary_suggestion(&env), first_tool.as_ref()) {
        (Some(primary), Some((_, tool, args)))
            if tool_call_matches_observer_suggestion(tool, args, primary) =>
        {
            Some(suggestion::ObserverResponseMode::Accept)
        }
        (Some(_), Some(_)) => Some(suggestion::ObserverResponseMode::Override),
        _ => None,
    };
    // Selection is emitted only for the Coder's explicit acceptance of this offer.
    let decision = if selected_id.is_some() {
        suggestion::ObserverResponseMode::Accept
    } else {
        explicit
            .or(inferred)
            .unwrap_or(suggestion::ObserverResponseMode::Defer)
    };
    let focus = if env.response_contract.focus_axes.is_empty() {
        "current blocker".to_string()
    } else {
        env.response_contract.focus_axes.join(", ")
    };
    let note = if env.runtime_replaced_proposal.is_some() {
        format!(
            "(observer contract) coder decision on the runtime-selected action: {}.",
            decision.label()
        )
    } else {
        match decision {
            suggestion::ObserverResponseMode::Accept => {
                "(observer contract) coder accepted the latest observer suggestion."
            }
            suggestion::ObserverResponseMode::Override => {
                "(observer contract) coder overrode the latest observer suggestion."
            }
            suggestion::ObserverResponseMode::Defer => {
                "(observer contract) coder deferred the latest observer suggestion."
            }
        }
        .to_owned()
    };
    if let Some(session) = app.coder_session.as_ref() {
        let evidence =
            agent::evidence_packet::project(&session.messages, app.project_test_cmd.as_deref());
        let actions: Vec<_> = evidence
            .actions
            .iter()
            .filter(|a| !app.active_observer_start.contains(&a.call_id))
            .collect();
        let executed = actions.iter().any(|a| a.executed == Some(true));
        let succeeded = if actions.is_empty() || actions.iter().any(|a| a.succeeded.is_none()) {
            None
        } else {
            Some(actions.iter().all(|a| a.succeeded == Some(true)))
        };
        let (suggestion_execution, runtime_selected_execution) =
            super::action_receipts(&env, &actions);
        let suggestion_executed = suggestion_execution
            .as_ref()
            .and_then(|receipt| receipt.executed);
        let suggestion_succeeded = suggestion_execution
            .as_ref()
            .and_then(|receipt| receipt.succeeded);
        let receipt = crate::work_budget::AssistReceipt {
            assist_id,
            continuation_id: app.coder_generation,
            decision: decision.label().into(),
            call_ids: actions.iter().map(|a| a.call_id.clone()).collect(),
            executed,
            succeeded,
            completed: app.coder_completed,
            pending_exact_checks: evidence.pending_exact_checks,
            suggestion_execution,
            runtime_selected_execution,
            first_native_action: bound_first_action(
                &env,
                &session.messages,
                &evidence.actions,
                &app.active_observer_start,
                first_tool.as_ref(),
                selected_id.as_deref(),
            ),
        };
        if let Err(error) = app.work_budget.record_assist(receipt) {
            app.coder
                .push_tool(format!("Could not save assist receipt: {error}"));
        }
        if env.response_contract.required {
            app.coder.push_tool(format!(
                "{note} continuation_executed={executed} continuation_succeeded={succeeded:?} suggested_action_executed={suggestion_executed:?} suggested_action_succeeded={suggestion_succeeded:?} completed={:?}; focus: {focus}",
                app.coder_completed
            ));
        }
    } else if env.response_contract.required {
        app.coder.push_tool(format!(
            "{note} Execution evidence unavailable. focus: {focus}"
        ));
    }
}
