use super::*;
use crate::tui::agent::{self, RecoveryGovernor, RecoveryStage, VerificationLevel};

#[path = "recovery_focus_tests/integration_probe.rs"]
mod integration_probe;

const CHECK: &str = "spiral-coder --tui-replay .spiral-coder/tui_replay.json";
const TARGET: &str = ".spiral-coder/tui_replay.json";

fn call(id: &str, name: &str, arguments: Value) -> ToolCallData {
    ToolCallData {
        thought_signature: None,
        id: id.into(),
        name: name.into(),
        arguments: arguments.to_string(),
    }
}

fn append(messages: &mut Vec<Value>, tc: &ToolCallData, result: Value) {
    messages.push(json!({"role":"assistant","tool_calls":[{"id":tc.id,"function":{"name":tc.name,"arguments":tc.arguments}}]}));
    messages.push(result);
}

fn context() -> ExecVerificationContext<'static> {
    ExecVerificationContext::from_root(Some(CHECK), "Repair the existing replay")
}

#[test]
fn pending_verification_hint_names_the_failing_test_as_diagnostic_context() {
    let focus = RecoveryFocus {
        pending: Some(FailureFocus {
            path: "src/tui/agent/merge_approval.rs".into(),
            diagnostic: "thread 'tui::agent::merge_approval::tests::failed_case_is_blocked_even_if_approved' panicked at src/tui/agent/merge_approval.rs:93:9:".into(),
            check: "cargo test -q tui::agent::merge_approval::tests::".into(),
            observation: Observation::Unlocalized,
            location: LocationEvidence::Current,
        }),
        deferred: Vec::new(),
    };

    let hint = focus.hint().expect("pending failure hint");
    assert!(hint.contains("\"failing_tests\":[\"tui::agent::merge_approval::tests::failed_case_is_blocked_even_if_approved\"]"));
    assert!(hint.contains(
        "failing: tui::agent::merge_approval::tests::failed_case_is_blocked_even_if_approved"
    ));
    assert!(hint.contains("diagnostic only"));
}

fn exec_output(status: &str, root: &Path) -> String {
    agent::inject_cwd(status, &format!("cwd: {}", root.display()), None)
}

fn failed_json(root: &Path) -> (ToolCallData, String) {
    let tc = call(
        "bad-edit",
        "write_file",
        json!({"path":TARGET,"content":"{\"a\":1,}"}),
    );
    let (mut result, error) =
        crate::file_tools::tool_write_file(TARGET, "{\"a\":1,}", root.to_str());
    assert!(!error);
    let error = serde_json::from_str::<Value>("{\"a\":1,}").unwrap_err();
    result.push_str(&format!("\n[auto-test] ✗ FAILED (exit 1)\nError: failed to parse JSON: expected key at line {} column {}", error.line(), error.column()));
    (tc, result)
}

fn focused(root: &Path) -> (RecoveryGovernor, Vec<Value>) {
    let (tc, result) = failed_json(root);
    let mut g = RecoveryGovernor {
        required_verification: VerificationLevel::Behavioral,
        ..Default::default()
    };
    g.focus
        .record_result(&tc, &result, root.to_str(), Some(CHECK), &context());
    g.on_successful_edit(AutoTestOutcome::Failed, None);
    assert!(g.focus.requires_read());
    let mut messages = vec![json!({"role":"user","content":"Repair the existing replay"})];
    append(&mut messages, &tc, g.focus.tool_message(&tc, result));
    (g, messages)
}

fn read_target(g: &mut RecoveryGovernor, root: &Path) -> (ToolCallData, String) {
    let read = call(
        "read-target",
        "read_file",
        json!({"path":format!("./{TARGET}")}),
    );
    let (output, error) = crate::file_tools::tool_read_file(TARGET, root.to_str());
    assert!(!error);
    g.focus
        .record_result(&read, &output, root.to_str(), Some(CHECK), &context());
    g.on_diagnostic_result(true);
    (read, output)
}

#[test]
fn semantic_replay_failure_retains_exact_input_focus_through_history_and_resume() {
    let root = tempfile::tempdir().unwrap();
    let mut spec: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/runtime-benchmark-plan-tui-replay/.spiral-coder/tui_replay.json"
    ))
    .unwrap();
    spec["cases"][0]["observer_response"] = json!({"suggestions":[{"kind":"replay"}]});
    spec["cases"][0]["checks"] = json!([{"kind":"suggestion_parsed"}]);
    let source = spec.to_string();
    let (written, error) =
        crate::file_tools::tool_write_file(TARGET, &source, root.path().to_str());
    assert!(!error);
    let report = crate::tui_replay::replay_spec_for_test(
        &root.path().join(TARGET),
        root.path(),
        &root.path().join("reports"),
    )
    .unwrap();
    assert_eq!(report.summary.failed, 1);
    let error = format!(
        "Error: {}",
        crate::tui_replay::diagnostics::failed_report(&report)
    );
    let output = format!(
        "{written}{}",
        agent::failure_diagnostics::automatic_test_output(
            "",
            &error,
            1,
            root.path().to_str().unwrap(),
        )
    );
    let compact = agent::compact_success_tool_result_for_history("write_file", &output);
    assert!(compact.contains("suggestion_parsed=false"));
    assert!(compact.contains("observer_response needs"));
    let tc = call(
        "semantic-failure",
        "write_file",
        json!({"path":TARGET,"content":source}),
    );
    let mut focus = RecoveryFocus::default();
    focus.record_result(&tc, &compact, root.path().to_str(), Some(CHECK), &context());
    assert!(focus.requires_read());
    let mut messages = Vec::new();
    append(&mut messages, &tc, focus.tool_message(&tc, compact));
    let resumed = RecoveryFocus::from_messages(&messages, root.path().to_str(), Some(CHECK));
    assert_eq!(resumed, focus);
    assert!(!resumed.repaired());
    assert!(resumed.hint().unwrap().contains(TARGET));
}

#[test]
fn empty_replay_checks_localize_real_loader_error_and_survive_role_handoff() {
    let root = tempfile::tempdir().unwrap();
    let mut spec: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/runtime-benchmark-plan-tui-replay/.spiral-coder/tui_replay.json"
    ))
    .unwrap();
    spec["cases"][0]["observer_response"]["checks"] = spec["cases"][0]["checks"].take();
    spec["cases"][0].as_object_mut().unwrap().remove("checks");
    let source = spec.to_string();
    let (written, failed) =
        crate::file_tools::tool_write_file(TARGET, &source, root.path().to_str());
    assert!(!failed);
    let error = crate::tui_replay::replay_spec_for_test(
        &root.path().join(TARGET),
        root.path(),
        &root.path().join("reports"),
    )
    .unwrap_err();
    let output = format!(
        "{written}{}",
        agent::failure_diagnostics::automatic_test_output(
            "",
            &format!("Error: {error}"),
            1,
            root.path().to_str().unwrap()
        )
    );
    let compact = agent::compact_success_tool_result_for_history("write_file", &output);
    let tc = call(
        "missing-checks",
        "write_file",
        json!({"path":TARGET,"content":source}),
    );
    let mut focus = RecoveryFocus::default();
    focus.record_result(&tc, &compact, root.path().to_str(), Some(CHECK), &context());
    assert!(focus.requires_read(), "{compact}");
    let mut messages = vec![json!({"role":"user","content":"Repair replay"})];
    append(&mut messages, &tc, focus.tool_message(&tc, compact));
    let obligations = agent::task_obligations::project(&messages, Some(CHECK));
    assert_eq!(obligations.pending_recovery, vec![focus.hint().unwrap()]);
    assert!(obligations.pending_recovery[0].contains("nonempty array"));
    let mut g = RecoveryGovernor::default();
    g.restore_focus(&messages, root.path().to_str(), Some(CHECK));
    assert_eq!(g.stage, Some(RecoveryStage::Diagnose));
    g.on_diagnostic_result(true);
    assert_eq!(
        g.stage,
        Some(RecoveryStage::Diagnose),
        "unrelated diagnostics cannot replace the required read"
    );
    let (read, output) = read_target(&mut g, root.path());
    append(&mut messages, &read, g.focus.tool_message(&read, output));
    assert_eq!(g.stage, Some(RecoveryStage::Fix));
    assert!(
        agent::task_obligations::project(&messages, Some(CHECK)).pending_recovery[0]
            .contains("has been read")
    );
    assert!(g.focus.is_pending(), "a read is not a verified repair");
}

#[test]
fn unrelated_replay_cannot_mark_a_pending_repair_as_written_or_clear_its_check() {
    let root = tempfile::tempdir().unwrap();
    let (mut governor, mut messages) = focused(root.path());
    let (read, output) = read_target(&mut governor, root.path());
    append(
        &mut messages,
        &read,
        governor.focus.tool_message(&read, output),
    );
    let command = "spiral-coder tui-replay --spec other.json --filter existing";
    let replay = call("preliminary", "exec", json!({"command":command}));
    let output = exec_output("OK (exit_code: 0)", root.path());
    let before = governor.focus.clone();
    governor.focus.record_result(
        &replay,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    let classification = context().classify(command);
    governor.on_exec_result(classification.kind, classification.verification, true);
    assert_eq!(governor.focus, before);
    assert_eq!(governor.stage, Some(RecoveryStage::Fix));
    assert!(!governor.focus.repaired());
    append(
        &mut messages,
        &replay,
        governor.focus.tool_message(&replay, output),
    );
    let mut resumed = RecoveryGovernor::restore_from_session(
        &agent::FailureMemory::default(),
        &messages,
        VerificationLevel::Behavioral,
    );
    resumed.restore_focus(&messages, root.path().to_str(), Some(CHECK));
    assert_eq!(resumed.focus, before);
    assert_eq!(resumed.stage, Some(RecoveryStage::Fix));
}

#[test]
fn automatic_failure_keeps_exact_diagnosis_through_unrelated_successes_and_allows_read_backed_repair(
) {
    let root = tempfile::tempdir().unwrap();
    let (mut g, _) = focused(root.path());
    let harness = agent::TaskHarness::infer("Repair the existing replay", false);
    let repair = call(
        "repair",
        "patch_file",
        json!({"path":TARGET,"search":",}","replace":"}"}),
    );
    let block = g
        .maybe_block_tool(&repair, Some(CHECK), harness, false)
        .unwrap();
    assert!(block.contains(TARGET) && block.contains("read_file"));
    assert!(!block.contains("e.g. `pwd`"));
    for (tc, output) in [
        (
            call("pwd", "exec", json!({"command":"pwd"})),
            "OK (exit_code: 0)\n/workspace",
        ),
        (
            call("other", "read_file", json!({"path":"README.md"})),
            "[README.md] (1 lines, 8 bytes)\nREADME",
        ),
        (
            call("search", "search_files", json!({"pattern":"replay"})),
            "matches found",
        ),
    ] {
        g.focus
            .record_result(&tc, output, root.path().to_str(), Some(CHECK), &context());
        g.on_diagnostic_result(true);
        assert_eq!(g.stage, Some(RecoveryStage::Diagnose));
        assert!(g.focus.requires_read());
    }
    read_target(&mut g, root.path());
    assert_eq!(g.stage, Some(RecoveryStage::Fix));
    assert!(g
        .maybe_block_tool(&repair, Some(CHECK), harness, false)
        .is_none());
    let (result, error) =
        crate::file_tools::tool_patch_file(TARGET, ",}", "}", root.path().to_str());
    assert!(!error, "{result}");
    g.focus.record_result(
        &repair,
        &result,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    g.on_successful_edit(AutoTestOutcome::NotRun, None);
    assert_eq!(g.stage, Some(RecoveryStage::Verify));
    assert!(g.focus.repaired());
}

#[test]
fn cached_read_observes_but_blocked_and_failed_reads_do_not_claim_diagnosis() {
    for suffix in [
        "",
        " [⚡ cached — unchanged since last read]",
        " [pruned 4L]",
    ] {
        // Each case needs an actual failed edit, not an identical rewrite.
        let root = tempfile::tempdir().unwrap();
        let (mut g, _) = focused(root.path());
        let read = call("read", "read_file", json!({"path":TARGET}));
        g.focus.record_result(
            &read,
            "GOVERNOR BLOCKED",
            root.path().to_str(),
            Some(CHECK),
            &context(),
        );
        assert!(g.focus.requires_read());
        let output = format!("[{TARGET}] (1 lines, 8 bytes){suffix}\n{{\"a\":1,}}");
        g.focus.record_result(
            &read,
            &output,
            root.path().to_str(),
            Some(CHECK),
            &context(),
        );
        g.on_diagnostic_result(true);
        assert_eq!(g.stage, Some(RecoveryStage::Fix), "{suffix}");
    }
    let root = tempfile::tempdir().unwrap();
    let (mut g, _) = focused(root.path());
    std::fs::remove_file(root.path().join(TARGET)).unwrap();
    let read = call("missing", "read_file", json!({"path":TARGET}));
    let (output, error) = crate::file_tools::tool_read_file(TARGET, root.path().to_str());
    assert!(error);
    g.focus.record_result(
        &read,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    g.on_diagnostic_result(false);
    assert!(!g.focus.requires_read());
    assert!(g.focus.is_pending());
    assert!(g.focus.hint().unwrap().contains("read failed"));
    g.on_diagnostic_result(true);
    assert_eq!(g.stage, Some(RecoveryStage::Fix));
}

#[test]
fn failed_patch_auto_test_reads_actual_artifact_instead_of_raw_mutation_cache() {
    let root = tempfile::tempdir().unwrap();
    crate::file_tools::tool_write_file(TARGET, "{\"a\":1}", root.path().to_str());
    let edit = call(
        "patch",
        "patch_file",
        json!({"path":TARGET,"search":"}","replace":",}"}),
    );
    let (mut output, error) =
        crate::file_tools::tool_patch_file(TARGET, "}", ",}", root.path().to_str());
    assert!(!error);
    let content = std::fs::read_to_string(root.path().join(TARGET)).unwrap();
    let mut cache = std::collections::HashMap::new();
    cache.insert(
        root.path().join(TARGET).to_string_lossy().into_owned(),
        content,
    );
    output.push_str(&format!(
        "\n[auto-test] ✗ FAILED (exit 1)\nError: parse failed; path={TARGET}"
    ));
    let mut g = RecoveryGovernor::default();
    g.focus.record_result(
        &edit,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    g.on_successful_edit(AutoTestOutcome::Failed, None);
    let read = call("read", "read_file", json!({"path":TARGET}));
    let (output, error) = g
        .focus
        .read_for_diagnosis(&read, root.path().to_str(), &mut cache)
        .unwrap();
    assert!(!error);
    assert!(output.starts_with(&format!("[{TARGET}] (")));
    assert_eq!(
        cache.get(&root.path().join(TARGET).to_string_lossy().into_owned()),
        Some(&output),
        "the fresh read receipt must also satisfy write_file's prior-read gate"
    );
    g.focus.record_result(
        &read,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    g.on_diagnostic_result(true);
    assert_eq!(g.stage, Some(RecoveryStage::Fix));
}

#[test]
fn unrelated_checks_cannot_clear_focus_or_certify_completion() {
    let root = tempfile::tempdir().unwrap();
    let (mut g, mut messages) = focused(root.path());
    read_target(&mut g, root.path());
    let approved = "python approved_other_check.py";
    let task = format!(
        "<observer_benchmark_plan>\nrequired_checks:\n- {approved}\n</observer_benchmark_plan>"
    );
    let ctx = ExecVerificationContext::from_root(Some(CHECK), &task);
    for command in ["pwd", "cargo test", approved] {
        let tc = call(command, "exec", json!({"command":command}));
        let output = "OK (exit_code: 0)";
        g.focus
            .record_result(&tc, output, root.path().to_str(), Some(CHECK), &ctx);
        let classification = ctx.classify(command);
        g.on_exec_result(classification.kind, classification.verification, true);
        append(&mut messages, &tc, g.focus.tool_message(&tc, output.into()));
        assert!(g.focus.is_pending());
        assert_ne!(g.stage, None);
        let mut outcome = agent::outcome::TaskOutcome::default();
        outcome.accept_done(&[]);
        assert!(!outcome.completed(&messages));
    }
    let tc = call("exact", "exec", json!({"command":CHECK}));
    g.focus.record_result(
        &tc,
        &exec_output("FAILED (exit_code: 1)", root.path()),
        root.path().to_str(),
        Some(CHECK),
        &ctx,
    );
    assert!(g.focus.is_pending());
    assert!(
        !g.focus.requires_read(),
        "a fresh failure without location needs broader diagnosis"
    );
    g.focus.record_result(
        &tc,
        "GOVERNOR BLOCKED",
        root.path().to_str(),
        Some(CHECK),
        &ctx,
    );
    assert!(g.focus.is_pending());
    g.focus.record_result(
        &tc,
        &exec_output("OK (exit_code: 0)", root.path()),
        root.path().to_str(),
        Some(CHECK),
        &ctx,
    );
    let classification = ctx.classify(CHECK);
    g.on_exec_result(classification.kind, classification.verification, true);
    assert!(!g.focus.is_pending());
    assert_eq!(g.stage, None);
}

#[test]
fn repair_snapshot_survives_valid_disk_pruning_resume_and_later_reads() {
    let root = tempfile::tempdir().unwrap();
    let (mut g, mut messages) = focused(root.path());
    let (tc, output) = read_target(&mut g, root.path());
    append(&mut messages, &tc, g.focus.tool_message(&tc, output));
    let repair = call(
        "shell-repair",
        "exec",
        json!({"command":"python repair_fixture.py"}),
    );
    std::fs::write(root.path().join(TARGET), "{\"a\":1}").unwrap();
    g.focus.record_result(
        &repair,
        "OK (exit_code: 0)",
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    g.on_exec_result(ExecKind::Action, None, true);
    append(
        &mut messages,
        &repair,
        g.focus.tool_message(&repair, "OK (exit_code: 0)".into()),
    );
    assert!(g.focus.repaired());
    let (tc, output) = read_target(&mut g, root.path());
    append(&mut messages, &tc, g.focus.tool_message(&tc, output));
    assert!(g.focus.repaired());
    for index in 0..35 {
        let tc = call(&format!("later-{index}"), "exec", json!({"command":"pwd"}));
        append(
            &mut messages,
            &tc,
            json!({"role":"tool","tool_call_id":tc.id,"content":"OK (exit_code: 0)"}),
        );
    }
    agent::message_window::prune_message_window_with_context(&mut messages, &context());
    messages.push(crate::task_origin::user_message(
        "Resume",
        crate::task_origin::MessageOrigin::Runtime,
    ));
    let mut resumed = RecoveryGovernor::default();
    resumed.restore_focus(&messages, root.path().to_str(), Some(CHECK));
    assert_eq!(resumed.stage, Some(RecoveryStage::Verify));
    assert_eq!(resumed.focus, g.focus);
    let verify = call("verify", "exec", json!({"command":CHECK}));
    resumed.focus.record_result(
        &verify,
        &exec_output("OK (exit_code: 0)", root.path()),
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    append(
        &mut messages,
        &verify,
        resumed
            .focus
            .tool_message(&verify, "OK (exit_code: 0)".into()),
    );
    for index in 0..35 {
        let tc = call(&format!("clear-{index}"), "exec", json!({"command":"pwd"}));
        append(
            &mut messages,
            &tc,
            json!({"role":"tool","tool_call_id":tc.id,"content":"OK (exit_code: 0)"}),
        );
    }
    agent::message_window::prune_message_window_with_context(&mut messages, &context());
    assert!(
        !RecoveryFocus::from_messages(&messages, root.path().to_str(), Some(CHECK)).is_pending()
    );
}

#[test]
fn changed_configured_auto_test_cannot_clear_original_check_and_restore_preserves_newer_failure() {
    let root = tempfile::tempdir().unwrap();
    let (mut g, mut messages) = focused(root.path());
    let (read, output) = read_target(&mut g, root.path());
    append(&mut messages, &read, g.focus.tool_message(&read, output));
    let edit = call("new-check-edit", "patch_file", json!({"path":TARGET}));
    let output = "OK: patched 'fixture.json'\n[auto-test] ✓ PASSED (exit 0)";
    g.focus.record_result(
        &edit,
        output,
        root.path().to_str(),
        Some("cargo check"),
        &context(),
    );
    g.on_successful_edit(AutoTestOutcome::Passed, Some(VerificationLevel::Build));
    assert!(g.focus.is_pending());
    append(
        &mut messages,
        &edit,
        g.focus.tool_message(&edit, output.into()),
    );
    let mut after_edit = RecoveryGovernor::default();
    after_edit.restore_focus(&messages, root.path().to_str(), Some("cargo check"));
    assert_eq!(after_edit.stage, Some(RecoveryStage::Verify));
    let different_failure = format!("OK: patched '{TARGET}'\n[auto-test] ✗ FAILED (exit 1)\nError: changed check failed; path={TARGET}");
    g.focus.record_result(
        &edit,
        &different_failure,
        root.path().to_str(),
        Some("cargo check"),
        &context(),
    );
    assert!(g.focus.requires_read());
    assert!(g.focus.contains_check(CHECK));
    assert!(g.focus.check_matches("cargo check"));
    g.focus.record_result(
        &edit,
        output,
        root.path().to_str(),
        Some("cargo check"),
        &context(),
    );
    assert!(g.focus.is_pending());
    assert!(g.focus.check_matches(CHECK));
    let failure = call("failed-repair", "patch_file", json!({"path":TARGET}));
    append(
        &mut messages,
        &failure,
        g.focus.tool_message(&failure, "ERROR: no matches".into()),
    );
    let mut resumed = RecoveryGovernor {
        stage: Some(RecoveryStage::Diagnose),
        ..Default::default()
    };
    resumed.restore_focus(&messages, root.path().to_str(), Some(CHECK));
    assert_eq!(resumed.stage, Some(RecoveryStage::Diagnose));
    g.focus
        .record_result(&edit, output, root.path().to_str(), Some(CHECK), &context());
    assert!(!g.focus.is_pending());
}

#[test]
fn exact_check_needs_runtime_root_cwd_not_another_project_or_printed_location() {
    let root = tempfile::tempdir().unwrap();
    let nested = root.path().join("passing-subproject");
    std::fs::create_dir(&nested).unwrap();
    let (mut g, _) = focused(root.path());
    let tc = call("check", "exec", json!({"command":CHECK}));
    for output in [
        "OK (exit_code: 0)".to_string(),
        exec_output("OK (exit_code: 0)", &nested),
        format!("OK (exit_code: 0)\nstdout:\ncwd: {}", root.path().display()),
        exec_output(
            &format!("OK (exit_code: 0)\nstdout:\ncwd: {}", root.path().display()),
            &nested,
        ),
    ] {
        g.focus
            .record_result(&tc, &output, root.path().to_str(), Some(CHECK), &context());
        assert!(g.focus.is_pending(), "{output}");
    }
    g.focus.record_result(
        &tc,
        &exec_output("OK (exit_code: 0)", root.path()),
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    assert!(!g.focus.is_pending());
}

#[test]
fn localization_rejects_unrelated_paths_unknown_outputs_and_unconfirmed_json_positions() {
    let root = tempfile::tempdir().unwrap();
    let (tc, _) = failed_json(root.path());
    for diagnostic in [
        "running 2 tests",
        "Error: other/.spiral-coder/tui_replay.json:9:1 invalid",
        "Error: failed to parse JSON at line 99 column 99",
        "Error: src/unrelated.rs:9:1 invalid",
    ] {
        let mut focus = RecoveryFocus::default();
        let result = format!("OK: wrote '{TARGET}'\n[auto-test] ✗ FAILED (exit 1)\n{diagnostic}");
        focus.record_result(&tc, &result, root.path().to_str(), Some(CHECK), &context());
        assert!(!focus.is_pending(), "{diagnostic}");
    }
    let mut focus = RecoveryFocus::default();
    focus.record_result(&tc, &format!("OK: wrote '{TARGET}'\n+[auto-test] source marker\n+Error: parse failed; path={TARGET}\n[auto-test] ✗ FAILED (exit 1)\nrunning 2 tests"), root.path().to_str(), Some(CHECK), &context());
    assert!(
        !focus.is_pending(),
        "diff-owned diagnostics are not automatic-test output"
    );
    for diagnostic in [
        format!("Error: parse failed; path={TARGET}"),
        format!(" --> {TARGET}:3:1"),
        format!("  File \"{TARGET}\", line 3, in main"),
    ] {
        let mut focus = RecoveryFocus::default();
        let result = format!("OK: wrote '{TARGET}'\n[auto-test] ✗ FAILED (exit 1)\n{diagnostic}");
        focus.record_result(&tc, &result, root.path().to_str(), Some(CHECK), &context());
        assert!(focus.requires_read(), "{diagnostic}");
    }
}

#[test]
fn snapshots_require_correlated_current_task_results_and_preserve_local_only_transport() {
    let root = tempfile::tempdir().unwrap();
    let (g, messages) = focused(root.path());
    let snapshot = messages.last().unwrap().clone();
    assert!(!RecoveryFocus::from_messages(&[snapshot], None, None).is_pending());
    let mut new_task = messages.clone();
    new_task.push(json!({"role":"user","content":"A different task"}));
    assert!(!RecoveryFocus::from_messages(&new_task, None, None).is_pending());
    let mut session = crate::agent_session::AgentSession::new(None, None, None, None, messages);
    session = serde_json::from_str(&serde_json::to_string(&session).unwrap()).unwrap();
    assert_eq!(
        RecoveryFocus::from_messages(&session.messages, None, None),
        g.focus
    );
    assert!(crate::task_origin::provider_messages(&session.messages)
        .iter()
        .all(|message| message.get(METADATA_KEY).is_none()));
}

#[cfg(unix)]
#[test]
fn pathless_json_fallback_never_follows_an_outside_root_symlink() {
    let outside = tempfile::tempdir().unwrap();
    let (tc, output) = failed_json(outside.path());
    let root = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(
        outside.path().join(".spiral-coder"),
        root.path().join(".spiral-coder"),
    )
    .unwrap();
    let mut focus = RecoveryFocus::default();
    focus.record_result(&tc, &output, root.path().to_str(), Some(CHECK), &context());
    assert!(!focus.is_pending());
}

#[test]
fn repaired_schema_error_gives_way_to_current_pathless_cause_through_resume_and_pruning() {
    let root = tempfile::tempdir().unwrap();
    let edit = call("schema-edit", "write_file", json!({"path":TARGET}));
    let content = json!({"version":1,"cases":[{"id":"review-panel-replay-sensitive","prompt":"Test review panel replay","checks":[{"kind":"replay_spec_includes"}],"coder_messages":[{"role":"user","content":"Test review panel replay"}],"observer_response":{"summary":"Review panel replay","suggestions":[]}}]}).to_string();
    let (mut output, error) =
        crate::file_tools::tool_write_file(TARGET, &content, root.path().to_str());
    assert!(!error);
    output.push_str(&format!("\n[auto-test] ✗ FAILED (exit 1)\nError: failed to parse tui replay spec: unknown variant `replay_spec_includes` at line 1 column 40; path={TARGET}"));
    let mut g = RecoveryGovernor::default();
    g.focus.record_result(
        &edit,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    g.on_successful_edit(AutoTestOutcome::Failed, None);
    let mut messages = vec![json!({"role":"user","content":"Repair the replay fixture"})];
    append(&mut messages, &edit, g.focus.tool_message(&edit, output));
    read_target(&mut g, root.path());
    let repair = call("schema-repair", "patch_file", json!({"path":TARGET}));
    let (mut output, error) = crate::file_tools::tool_patch_file(
        TARGET,
        "replay_spec_includes",
        "suggestion_parsed",
        root.path().to_str(),
    );
    assert!(!error);
    assert!(serde_json::from_str::<crate::tui_replay::TuiReplaySpec>(
        &std::fs::read_to_string(root.path().join(TARGET)).unwrap()
    )
    .is_ok());
    output.push_str("\n[auto-test] ✗ FAILED (exit 1)\nError: could not infer a stuck target from coder_messages; {\"roles\":{\"assistant\":0,\"tool\":0,\"user\":1}}\nError: tui-replay target requires a completed failure-like assistant message in top-level coder_messages.");
    g.focus.record_result(
        &repair,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    g.on_successful_edit(AutoTestOutcome::Failed, None);
    append(
        &mut messages,
        &repair,
        g.focus.tool_message(&repair, output),
    );
    assert!(g.focus.is_pending());
    assert!(!g.focus.requires_read());
    let hint = g.focus.hint().unwrap();
    assert!(hint.contains("could not infer a stuck target"));
    assert!(hint.contains("last_confirmed_path"));
    assert!(!hint.contains("replay_spec_includes") && !hint.contains("Read this exact path"));
    let (read, output) = read_target(&mut g, root.path());
    append(&mut messages, &read, g.focus.tool_message(&read, output));
    assert_eq!(
        g.focus.pending.as_ref().unwrap().observation,
        Observation::Unlocalized
    );
    assert_eq!(g.stage, Some(RecoveryStage::Fix));
    assert!(g.focus.hint().unwrap().contains("last_confirmed_path"));
    for index in 0..35 {
        let tc = call(
            &format!("diagnostic-{index}"),
            "exec",
            json!({"command":"pwd"}),
        );
        append(
            &mut messages,
            &tc,
            json!({"role":"tool","tool_call_id":tc.id,"content":"OK (exit_code: 0)"}),
        );
    }
    agent::message_window::prune_message_window_with_context(&mut messages, &context());
    let restored = RecoveryFocus::from_messages(&messages, root.path().to_str(), Some(CHECK));
    assert_eq!(restored, g.focus);
    let mut outcome = agent::outcome::TaskOutcome::default();
    outcome.accept_done(&[]);
    assert!(!outcome.completed(&messages));
    let action = call(
        "repair-attempt",
        "exec",
        json!({"command":"python repair_fixture.py"}),
    );
    g.focus.record_result(
        &action,
        "OK (exit_code: 0)",
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    assert!(g.focus.repaired());
    assert!(g.focus.hint().unwrap().contains("last_confirmed_path"));
    append(
        &mut messages,
        &action,
        g.focus.tool_message(&action, "OK (exit_code: 0)".into()),
    );
    assert_eq!(RecoveryFocus::from_messages(&messages, None, None), g.focus);
}

#[test]
fn original_exec_failures_refresh_cause_while_newer_checks_keep_their_own_diagnosis() {
    let root = tempfile::tempdir().unwrap();
    let (mut g, _) = focused(root.path());
    let check = call("check", "exec", json!({"command":CHECK}));
    let output = exec_output(
        "FAILED (exit_code: 1)\nError: could not infer a stuck target from coder_messages",
        root.path(),
    );
    g.focus.record_result(
        &check,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    assert!(!g.focus.requires_read());
    let pending = g.focus.pending.as_ref().unwrap();
    assert_eq!(pending.location, LocationEvidence::LastConfirmed);
    assert_eq!(pending.observation, Observation::Unlocalized);
    assert!(pending.diagnostic.contains("stuck target"));
    let unchanged = g.focus.clone();
    let other = call("other-check", "exec", json!({"command":"cargo check"}));
    g.focus.record_result(
        &other,
        &exec_output("FAILED (exit_code: 1)\nError: another cause", root.path()),
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    assert!(g.focus.check_matches("cargo check"));
    assert_eq!(g.focus.deferred, vec![unchanged.pending.clone().unwrap()]);
    assert!(!g.focus.requires_read());
    let edit = call(
        "different-config-edit",
        "patch_file",
        json!({"path":TARGET}),
    );
    g.focus.record_result(&edit, &format!("OK: patched '{TARGET}'\n[auto-test] ✗ FAILED (exit 1)\nError: another check; path={TARGET}"), root.path().to_str(), Some("cargo check"), &context());
    assert!(g.focus.check_matches("cargo check"));
    assert_eq!(g.focus.required_read().unwrap().path, TARGET);
    assert_eq!(g.focus.deferred, vec![unchanged.pending.unwrap()]);
    let current = exec_output(
        &format!("FAILED (exit_code: 1)\nError: invalid replay data; path={TARGET}"),
        root.path(),
    );
    g.focus.record_result(
        &check,
        &current,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    assert!(g.focus.requires_read());
    assert_eq!(
        g.focus.pending.as_ref().unwrap().location,
        LocationEvidence::Current
    );
    assert!(g.focus.hint().unwrap().contains("invalid replay data"));
    assert!(!g.focus.hint().unwrap().contains("last_confirmed_path"));
}

#[test]
fn legacy_stale_snapshot_refreshes_only_with_matching_check_and_correlated_failure() {
    let root = tempfile::tempdir().unwrap();
    let (g, mut messages) = focused(root.path());
    let repair = call("legacy-repair", "patch_file", json!({"path":TARGET}));
    let (mut output, error) =
        crate::file_tools::tool_patch_file(TARGET, ",}", "}", root.path().to_str());
    assert!(!error);
    output.push_str("\n[auto-test] ✗ FAILED (exit 1)\nError: could not infer a stuck target from coder_messages");
    let mut legacy = g.focus.tool_message(&repair, output);
    legacy[METADATA_KEY]["version"] = json!(1);
    legacy[METADATA_KEY]["state"]["pending"]
        .as_object_mut()
        .unwrap()
        .remove("location");
    append(&mut messages, &repair, legacy);
    let read = call("legacy-read", "read_file", json!({"path":TARGET}));
    let (output, error) = crate::file_tools::tool_read_file(TARGET, root.path().to_str());
    assert!(!error);
    let mut old_read = g.focus.tool_message(&read, output);
    old_read[METADATA_KEY]["version"] = json!(1);
    old_read[METADATA_KEY]["state"]["pending"]
        .as_object_mut()
        .unwrap()
        .remove("location");
    append(&mut messages, &read, old_read);
    let action = call(
        "legacy-action",
        "exec",
        json!({"command":"python repair_fixture.py"}),
    );
    let mut old_action = g.focus.tool_message(&action, "OK (exit_code: 0)".into());
    old_action[METADATA_KEY]["version"] = json!(1);
    old_action[METADATA_KEY]["state"]["pending"]
        .as_object_mut()
        .unwrap()
        .remove("location");
    append(&mut messages, &action, old_action);
    let migrated = RecoveryFocus::from_messages(&messages, root.path().to_str(), Some(CHECK));
    assert!(migrated.is_pending());
    assert!(!migrated.requires_read());
    let hint = migrated.hint().unwrap();
    assert!(
        hint.contains("could not infer a stuck target") && hint.contains("last_confirmed_path")
    );
    assert!(!hint.contains("expected key"));
    for check in [None, Some("another check")] {
        assert_eq!(
            RecoveryFocus::from_messages(&messages, root.path().to_str(), check),
            g.focus
        );
    }
    let mut uncorrelated = messages;
    uncorrelated.push(json!({"role":"tool","tool_call_id":"unknown","content":"OK: patched 'file'\n[auto-test] ✗ FAILED (exit 1)\nError: invented cause"}));
    assert_eq!(
        RecoveryFocus::from_messages(&uncorrelated, root.path().to_str(), Some(CHECK)),
        migrated
    );
}

#[test]
fn correlated_range_read_advances_diagnosis_and_survives_resume() {
    let root = tempfile::tempdir().unwrap();
    let (mut governor, mut messages) = focused(root.path());
    let target = root.path().join(TARGET);
    let content = std::fs::read_to_string(&target).unwrap();
    std::fs::write(target, format!("{content}{}", "\n".repeat(21))).unwrap();
    let args = json!({"path":TARGET,"start_line":1,"end_line":20});
    let read = call("ranged-diagnosis", "read_file", args.clone());
    let (output, failed) = crate::file_tools::read_range::execute_args(&args, root.path().to_str());
    assert!(!failed);
    assert!(!crate::file_tools::read_range::full_snapshot(&output));
    for invalid in [
        output.replacen("lines 1-20", "lines 2-20", 1),
        output.replacen("partial file]", "partial file] arbitrary", 1),
    ] {
        let mut focus = governor.focus.clone();
        focus.record_result(
            &read,
            &invalid,
            root.path().to_str(),
            Some(CHECK),
            &context(),
        );
        assert!(focus.requires_read());
    }
    governor.focus.record_result(
        &read,
        &output,
        root.path().to_str(),
        Some(CHECK),
        &context(),
    );
    assert!(governor.focus.observed());
    governor.on_diagnostic_result(true);
    assert_eq!(governor.stage, Some(RecoveryStage::Fix));
    append(
        &mut messages,
        &read,
        governor.focus.tool_message(&read, output),
    );
    let restored = RecoveryFocus::from_messages(&messages, root.path().to_str(), Some(CHECK));
    assert!(restored.observed());
    assert!(restored.progress_survives(&messages, root.path().to_str(), Some(CHECK)));
}

fn s25_visible_failure(observation: Observation, location: LocationEvidence) -> RecoveryGovernor {
    // Sealed S25 round 6: the protected visible check failed, its last confirmed
    // path is the test file, and the current location is unknown.
    RecoveryGovernor {
        stage: Some(RecoveryStage::Diagnose),
        required_verification: VerificationLevel::Behavioral,
        focus: RecoveryFocus {
            pending: Some(FailureFocus {
                path: "scripts/status_visible.py".into(),
                diagnostic: "FAIL: test_status_summarizes_completed_and_interrupted_records (scripts.status_visible.StatusVisible.test_status_summarizes_completed_and_interrupted_records)".into(),
                check: "python3 -S -m unittest -v scripts.status_visible".into(),
                observation,
                location,
            }),
            deferred: Vec::new(),
        },
    }
}

#[test]
fn an_unrelated_passing_check_keeps_the_diagnosis_of_an_unlocalized_failure() {
    let rerun = call(
        "visible",
        "exec",
        json!({"command":"python3 -S -m unittest -v scripts.status_visible"}),
    );
    for observation in [Observation::Unlocalized, Observation::Unavailable] {
        let mut g = s25_visible_failure(observation, LocationEvidence::LastConfirmed);
        // A diagnostic read of the implementation reaches the fix stage.
        g.on_diagnostic_result(true);
        assert_eq!(g.stage, Some(RecoveryStage::Fix));
        // `cargo test --bin` then passes. The visible failure is still pending,
        // and the diagnosis already made for it stands.
        g.on_exec_result(ExecKind::Verify, Some(VerificationLevel::Behavioral), true);
        assert!(g.focus.is_pending());
        assert_eq!(g.stage, Some(RecoveryStage::Fix), "{observation:?}");
        assert_eq!(
            g.maybe_block_tool(
                &rerun,
                None,
                agent::TaskHarness::infer("Implement coupled-status", false),
                false
            ),
            None
        );
        // A failure still re-opens diagnosis.
        g.on_exec_result(ExecKind::Verify, Some(VerificationLevel::Behavioral), false);
        assert_eq!(g.stage, Some(RecoveryStage::Diagnose));
    }
}

#[test]
fn unrelated_passing_checks_keep_the_existing_stage_rules_elsewhere() {
    // No diagnosis yet: an unrelated pass does not grant one.
    let mut g = s25_visible_failure(Observation::Unlocalized, LocationEvidence::LastConfirmed);
    g.on_exec_result(ExecKind::Verify, Some(VerificationLevel::Behavioral), true);
    assert_eq!(g.stage, Some(RecoveryStage::Diagnose));
    // An exact location still has to be read.
    let mut g = s25_visible_failure(Observation::AwaitingRead, LocationEvidence::Current);
    g.stage = Some(RecoveryStage::Fix);
    g.on_exec_result(ExecKind::Verify, Some(VerificationLevel::Behavioral), true);
    assert_eq!(g.stage, Some(RecoveryStage::Diagnose));
    // An observed location keeps fix; an attempted repair still needs its own check.
    let mut g = s25_visible_failure(Observation::Observed, LocationEvidence::Current);
    g.on_exec_result(ExecKind::Verify, Some(VerificationLevel::Behavioral), true);
    assert_eq!(g.stage, Some(RecoveryStage::Fix));
    let mut g = s25_visible_failure(Observation::RepairAttempted, LocationEvidence::Current);
    g.stage = Some(RecoveryStage::Fix);
    g.on_exec_result(ExecKind::Verify, Some(VerificationLevel::Behavioral), true);
    assert_eq!(g.stage, Some(RecoveryStage::Verify));
}

#[test]
fn authored_panic_sites_survive_restore_and_show_the_stopped_operations_to_both_roles() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = "tests/reading.rs";
    let check = "cargo test --test reading";
    let task = format!(
        "Repair reading.\n<task_requirements>\n{}\n</task_requirements>",
        json!({"version":1,"requirements":[{
            "id":"read","description":"Test the reader.","artifacts":[{"kind":"test","path":path}],"checks":[{"command":check}]
        }]})
    );
    let source = "fn test_case() {\n    setup().unwrap();\n    assert!(run());\n}\n";
    let (written, err) = crate::file_tools::tool_write_file(path, source, root.to_str());
    assert!(!err);
    let write = call("edit", "write_file", json!({"path":path,"content":source}));
    let mut messages = vec![json!({"role":"user","content":task})];
    append(
        &mut messages,
        &write,
        json!({"role":"tool","tool_call_id":"edit","content":written}),
    );
    let exec = call("check", "exec", json!({"command":check}));
    let failed = exec_output(&format!("FAILED (exit_code: 101)\nthread 'case' (123) panicked at {path}:2:14:\nmissing fixture"), root);
    let context = ExecVerificationContext::from_messages(Some(check), &messages);
    let mut focus = RecoveryFocus::default();
    focus.record_result(&exec, &failed, root.to_str(), Some(check), &context);
    append(&mut messages, &exec, focus.tool_message(&exec, failed));
    let restored: Vec<Value> =
        serde_json::from_slice(&serde_json::to_vec(&messages).unwrap()).unwrap();
    let obligations = agent::task_obligations::project_at(&restored, Some(check), root.to_str());
    let packet = json!({"task_obligations":obligations});
    let view = &packet["task_obligations"]["authored_test_failure"];
    assert_eq!(
        view["sites"],
        json!([{"kind":"test_panic","line":2,"current_source_line":"    setup().unwrap();"}])
    );
    let coder = agent::task_obligations::prompt(&restored, Some(check), root.to_str()).unwrap();
    let observer = crate::tui::events::observer_assist::build_tui_next_action_prompt(
        &packet,
        "en",
        "verification_failure",
    );
    for prompt in [coder, observer] {
        assert!(
            prompt.contains("current_source_line")
                && prompt.contains("which behavior remains unmeasured")
        );
    }
    assert_eq!(
        packet["task_obligations"]["required_diagnostic_read"]["path"],
        path
    );
    let tests = obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .unwrap();
    focus.mark_repair();
    assert!(focus.authored_test_failure(tests, root.to_str()).is_none());
}
