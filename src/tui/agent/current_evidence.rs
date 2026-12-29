//! Temporal labels for advisory/closeout projections. Historical exchanges stay
//! in the session; none of these labels creates proof or executes a suggestion.
use super::{
    evidence_packet::ActionEvidence, exec_verification::ExecVerificationContext, ExecKind,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Freshness {
    Current,
    Ambiguous,
    Superseded,
    BeforeMutation,
    Unexecuted,
    Pending,
}

pub(super) fn mark(
    actions: &mut [ActionEvidence],
    messages: &[Value],
    test_cmd: Option<&str>,
    mutation: Option<usize>,
) {
    let context = ExecVerificationContext::from_messages(test_cmd, messages);
    // Even an approved check can write a receipt. Never present an earlier read
    // as the latest file content after a subsequent process has run.
    let read_barrier = actions
        .iter()
        .filter(|a| {
            a.executed == Some(true)
                && (a.tool == "exec"
                    || crate::execution_evidence::file_edit_succeeded(
                        &a.tool,
                        a.result.as_deref().unwrap_or(""),
                    ))
        })
        .filter_map(|a| a.result_step)
        .max()
        .unwrap_or(0);
    let mut latest = std::collections::BTreeMap::new();
    let mut latest_exec = std::collections::BTreeMap::new();
    let mut latest_unscoped_exec = std::collections::BTreeMap::new();
    let latest_executed = actions
        .iter()
        .filter(|a| a.executed == Some(true))
        .filter_map(|a| a.result_step)
        .max()
        .unwrap_or(0);
    let key = |a: &ActionEvidence| {
        let arguments = if a.tool == "exec" {
            // Use the runtime location header, never a cwd printed in stdout.
            // Selection IDs label a command; they are not distinct executions.
            let cwd = a
                .exec_cwd
                .as_deref()
                .or_else(|| a.arguments["cwd"].as_str());
            serde_json::json!({"command":a.arguments["command"], "cwd":cwd})
        } else {
            a.arguments.clone()
        };
        (a.tool.clone(), arguments.to_string())
    };
    for action in actions.iter().filter(|a| a.executed == Some(true)) {
        let step = action.result_step.unwrap_or(0);
        latest
            .entry(key(action))
            .and_modify(|previous: &mut usize| *previous = (*previous).max(step))
            .or_insert(step);
        if action.tool == "exec" {
            if let Some(command) = action.arguments["command"].as_str() {
                latest_exec
                    .entry(command.to_owned())
                    .and_modify(|previous: &mut usize| *previous = (*previous).max(step))
                    .or_insert(step);
                if action.exec_cwd.is_none() {
                    latest_unscoped_exec
                        .entry(command.to_owned())
                        .and_modify(|previous: &mut usize| *previous = (*previous).max(step))
                        .or_insert(step);
                }
            }
        }
    }
    for action in actions {
        let Some(step) = action.result_step else {
            continue;
        };
        let barrier = if action.tool == "exec"
            && action.arguments["command"]
                .as_str()
                .is_some_and(|cmd| context.classify(cmd).kind == ExecKind::Verify)
        {
            mutation.unwrap_or(0)
        } else if matches!(
            action.tool.as_str(),
            "read_file" | "search_files" | "glob" | "list_dir"
        ) {
            read_barrier
        } else {
            mutation.unwrap_or(0)
        };
        // When either receipt lacks a native cwd, its requested cwd cannot
        // establish that these were executions in different directories.
        let ambiguous_rerun = action.tool == "exec"
            && action.arguments["command"].as_str().is_some_and(|command| {
                let latest_rerun = if action.exec_cwd.is_some() {
                    latest_unscoped_exec.get(command)
                } else {
                    latest_exec.get(command)
                };
                latest_rerun.is_some_and(|latest| *latest > step)
            });
        action.freshness = if action.executed != Some(true) {
            Freshness::Unexecuted
        } else if ambiguous_rerun
            || latest
                .get(&key(action))
                .is_some_and(|latest| *latest > step)
        {
            Freshness::Superseded
        } else if action.tool == "exec"
            && step < latest_executed
            && action.arguments["command"]
                .as_str()
                .is_some_and(|cmd| context.classify(cmd).kind == ExecKind::Action)
        {
            Freshness::Superseded
        } else if step < barrier {
            Freshness::BeforeMutation
        } else {
            Freshness::Current
        };
    }
}

fn rejected_edit(action: &Value) -> bool {
    action["freshness"] == "current"
        && action["executed"] == true
        && action["succeeded"] == false
        && action["edit_outcome"] == "failed"
}

pub(crate) fn has_current_rejected_edit(packet: &Value) -> bool {
    packet["execution_evidence"]["actions"]
        .as_array()
        .is_some_and(|actions| actions.iter().any(rejected_edit))
}

/// A recent receipt can describe an unsuccessful attempt. Its proposed
/// additions are not observations. Older atomic rollbacks can also include
/// numbered lines from the temporary buffer in the diagnostic.
fn omit_unwritten_diff(action: &mut Value) {
    if action["tool"] != "apply_diff" || !rejected_edit(action) {
        return;
    }
    if let Some(args) = action["arguments"].as_object_mut() {
        args.remove("diff");
    }
    if let Some((error, details)) = action["result"].as_str().and_then(|s| s.split_once('\n')) {
        if error.starts_with(crate::file_tools::edit_preview::REJECTED_TRAILER)
            && details.contains("input (before this hunk; diagnostic only)")
        {
            action["result"] = Value::String(error.to_owned());
        }
    }
}

/// Prompt view: remove historical outputs and duplicated UI digests so they
/// cannot compete with newer native receipts. Keep the full packet for audit.
pub(crate) fn observer_prompt_packet(packet: &Value) -> Value {
    let mut packet = packet.clone();
    if let Some(obligations) = packet.get_mut("task_obligations") {
        super::context_compaction::remove_repeated_pending_items(obligations);
    }
    super::acceptance_schema::compact_observer_summary(&mut packet);
    super::acceptance_schema::compact_observer_command_choices(&mut packet);
    let Some(actions) = packet["execution_evidence"]["actions"].as_array() else {
        return packet;
    };
    let input_call = packet["execution_evidence"]["cargo_input_handoff"]["tool_call_id"].as_str();
    let current = actions
        .iter()
        .filter(|a| a["freshness"] == "current")
        .map(|action| {
            let mut action = action.clone();
            omit_unwritten_diff(&mut action);
            if action["call_id"].as_str() != input_call {
                if let Some(obj) = action.as_object_mut() {
                    obj.remove("cargo_inputs");
                }
            }
            action
        })
        .collect::<Vec<_>>();
    let historical = actions.len() - current.len();
    if input_call.is_some() {
        // The current native action already carries this receipt.
        if let Some(obj) = packet["execution_evidence"].as_object_mut() {
            obj.remove("cargo_input_handoff");
        }
    }
    packet["execution_evidence"]["historical_action_count"] = serde_json::json!(historical);
    packet["execution_evidence"]["actions"] = serde_json::json!(current);
    packet["recent_tool_calls"] = Value::Null;
    packet["recent_tool_results"] = Value::Null;
    packet["recent_assistant_messages"] = Value::Null;
    packet["selected_failure_context"] = packet["actual_outcome"].take();
    if packet["task_obligations"]["report_repair"].is_object() {
        packet["selected_failure_kind"] = packet["failure_kind"].take();
        packet["selected_error_digest"] = packet["last_error_digest"].take();
        packet["current_blocker"] = serde_json::json!({
            "kind":"authored_report",
            "feedback": packet["task_obligations"]["report_repair"]["feedback"],
            "instruction":"Repair done.summary using the native report feedback. Selected historical failures do not require another read, edit or passed check. No-tool clarification remains available when uncertain."
        });
    }
    packet["evidence_precedence"] = serde_json::json!("execution_evidence contains current correlated results only. selected_failure_context and intent risks describe the selected historical failure, not a current file observation. Pending recovery and exact checks are native obligations, not an exhaustive semantic completion claim. Retain work_progress.original_human_task and acceptance_criteria when identifying unmet source work; a documentation-only proof requirement must not erase a requested source repair. work_progress records activity, not current filesystem differences or correctness. Do not repeat a check or read solely because the historical failure says stale.");
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn exchange(messages: &mut Vec<Value>, id: &str, tool: &str, args: Value, result: &str) {
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":tool,"arguments":args.to_string()}}]}),
            json!({"role":"tool","tool_call_id":id,"content":result}),
        ]);
    }
    #[test]
    fn observer_distinguishes_a_rejected_diff_from_a_current_read_on_resume() {
        let failed = json!({
            "call_id":"attempt","tool":"apply_diff","freshness":"current",
            "executed":true,"succeeded":false,"edit_outcome":"failed",
            "arguments":{"path":"status.rs","diff":"@@\n+never_written"},
            "result":"ERROR: could not safely ignore trailing `*** End Patch`; no hunks applied. hunk 2: old block not found\nHunk 2 input (before this hunk; diagnostic only):\n3 | simulated_value"
        });
        let read = json!({
            "call_id":"observed","tool":"read_file","freshness":"current",
            "executed":true,"arguments":{"path":"status.rs"},"result":"3 | written"
        });
        let packet = json!({"execution_evidence":{"actions":[failed,read]}});
        let projected = observer_prompt_packet(&packet);
        let actions = &projected["execution_evidence"]["actions"];
        assert_eq!(actions[1], read);
        assert_eq!(actions[0]["arguments"], json!({"path":"status.rs"}));
        assert_eq!(actions[0]["call_id"], "attempt");
        assert!(actions[0]["result"].as_str().unwrap().contains("hunk 2"));
        assert!(!projected.to_string().contains("simulated_value"));
        assert_eq!(packet["execution_evidence"]["actions"][0], failed);
        let mut missing = packet.clone();
        let real_context = "ERROR: no hunks applied (hunk 1: old block not found).\nHunk 1 input (before this hunk; diagnostic only):\n3 | real_value";
        missing["execution_evidence"]["actions"][0]["result"] = json!(real_context);
        let after = observer_prompt_packet(&missing);
        assert_eq!(
            after["execution_evidence"]["actions"][0]["result"],
            real_context
        );
        let mut partial = packet;
        partial["execution_evidence"]["actions"][0]["edit_outcome"] = json!("changed");
        partial["execution_evidence"]["actions"][0]["succeeded"] = json!(true);
        let after = observer_prompt_packet(&partial);
        assert_eq!(
            after["execution_evidence"]["actions"],
            partial["execution_evidence"]["actions"]
        );
    }

    #[test]
    fn current_receipt_supersedes_stale_history_through_resume_and_observer_prompt() {
        let mut messages = vec![json!({"role":"user","content":"Fix the receipt"})];
        exchange(
            &mut messages,
            "stale",
            "read_file",
            json!({"path":"receipt.txt"}),
            "[receipt.txt] (1 lines, 5 bytes)\nstale",
        );
        exchange(
            &mut messages,
            "edit",
            "exec",
            json!({"command":"printf verified-current > receipt.txt"}),
            "OK (exit_code: 0)",
        );
        exchange(
            &mut messages,
            "fresh",
            "read_file",
            json!({"path":"receipt.txt"}),
            "[receipt.txt] (1 lines, 16 bytes)\nverified-current",
        );
        exchange(
            &mut messages,
            "blocked",
            "exec",
            json!({"command":"touch receipt.txt"}),
            "GOVERNOR BLOCKED",
        );
        let resumed: Vec<Value> =
            serde_json::from_str(&serde_json::to_string(&messages).unwrap()).unwrap();
        let evidence = super::super::evidence_packet::project(&resumed, None);
        assert_eq!(evidence.actions[0].freshness, Freshness::Superseded);
        assert_eq!(evidence.actions[2].freshness, Freshness::Current);
        assert_eq!(evidence.actions[3].freshness, Freshness::Unexecuted);
        let prompt = observer_prompt_packet(
            &json!({"execution_evidence":evidence,"recent_tool_results":["stale"],"actual_outcome":"old failure"}),
        );
        let actions = prompt["execution_evidence"]["actions"].to_string();
        assert!(actions.contains("verified-current"));
        assert!(!actions.contains("stale"));
        assert!(prompt["recent_tool_results"].is_null());
        assert_eq!(prompt["selected_failure_context"], "old failure");
        messages.push(json!({"role":"user","content":"Another task"}));
        assert!(super::super::evidence_packet::project(&messages, None)
            .actions
            .is_empty());
    }
    #[test]
    fn later_failed_execution_invalidates_reads_but_unexecuted_refusal_does_not() {
        let mut messages = vec![json!({"role":"user","content":"Inspect data"})];
        exchange(
            &mut messages,
            "read",
            "read_file",
            json!({"path":"data"}),
            "[data] (1 lines, 2 bytes)\nok",
        );
        exchange(
            &mut messages,
            "reject",
            "exec",
            json!({"command":"rm data"}),
            "REJECTED BY USER",
        );
        assert_eq!(
            super::super::evidence_packet::project(&messages, None).actions[0].freshness,
            Freshness::Current
        );
        exchange(
            &mut messages,
            "failed",
            "exec",
            json!({"command":"printf partial > data; false"}),
            "FAILED (exit_code: 1)",
        );
        assert_eq!(
            super::super::evidence_packet::project(&messages, None).actions[0].freshness,
            Freshness::BeforeMutation
        );
    }
}
