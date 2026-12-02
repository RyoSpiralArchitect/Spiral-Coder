//! Preview the same recovery and progress checks that will run on the next Coder slice.
use super::*;
use serde_json::Value;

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
    let memory = FailureMemory::from_recent_messages(task, test);
    // For read-only file tools the required verification level and last edit step
    // do not change admission. A continuation restores the same recorded focus.
    let mut recovery =
        RecoveryGovernor::restore_from_session(&memory, task, VerificationLevel::Behavioral);
    recovery.restore_pending_edits(&edits);
    recovery.restore_focus(task, root, test);
    let call = ToolCallData {
        id: String::new(),
        name: tool.into(),
        arguments: args.to_string(),
        thought_signature: None,
    };
    let pending = if tool == "exec" && recovery.stage == Some(RecoveryStage::Verify) {
        task_harness::benchmark_proof::pending_commands(task, human, test)
    } else {
        Vec::new()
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
                cwd: root,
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
