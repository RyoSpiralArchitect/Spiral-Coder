//! Preview the same recovery and progress checks that will run on the next Coder slice.
use super::*;
use serde_json::Value;

pub(super) fn recovery(
    task: &[Value],
    test: Option<&str>,
    root: Option<&str>,
    edits: &edit_failure::EditFailureMemory,
) -> RecoveryGovernor {
    let memory = FailureMemory::from_recent_messages(task, test);
    let mut recovery =
        RecoveryGovernor::restore_from_session(&memory, task, VerificationLevel::Behavioral);
    recovery.restore_pending_edits(edits);
    recovery.restore_focus(task, root, test);
    recovery
}

pub(crate) fn block(
    messages: &[Value],
    test: Option<&str>,
    root: Option<&str>,
    tool: &str,
    args: &Value,
) -> Option<String> {
    let task = crate::task_origin::current_task_messages(messages);
    let human = crate::task_origin::root_user_text(task);
    let harness = TaskHarness::infer(human, is_root_read_only_observation_task(human));
    let context = exec_verification::ExecVerificationContext::from_messages(test, task);
    let edits = edit_failure::EditFailureMemory::from_messages(task, &context);
    let recovery = recovery(task, test, root, &edits);
    let mut call = ToolCallData {
        id: String::new(),
        name: tool.into(),
        arguments: args.to_string(),
        thought_signature: None,
    };
    if tool == "exec" && args.get("check_id").is_some() && args.get("command").is_none() {
        if let Err(error) = check_catalog::Catalog::from_root(human).resolve(&mut call, root) {
            return Some(error.to_string());
        }
    }
    let pending = if tool == "exec" && recovery.stage == Some(RecoveryStage::Verify) {
        task_harness::benchmark_proof::pending_commands(task, human, test)
    } else {
        Vec::new()
    };
    let cwd = if !pending.is_empty()
        && !args["cwd"]
            .as_str()
            .is_some_and(|cwd| std::path::Path::new(cwd).is_absolute())
    {
        recovery_focus::correlated_results(task)
            .filter_map(|(call, result)| {
                let text = result["content"].as_str()?;
                (call.name == "exec" && crate::execution_evidence::exec_may_have_run(text))
                    .then(|| crate::execution_evidence::exec_final_cwd(text))
                    .flatten()
            })
            .last()
            .or(root)
    } else {
        root
    };
    recovery
        .block_workspace_tool(
            &call,
            test,
            harness,
            false,
            &recovery_focus::RecoveryWorkspace {
                pending_checks: &pending,
                root,
                cwd,
                messages: task,
            },
        )
        .or_else(|| {
            build_progress_gate_block(
                harness,
                &call,
                task,
                recovery.stage,
                test,
                None,
                edits.count(),
            )
        })
        .or_else(|| observation_stall::unchanged_read_block(task, &call, root, test))
}
