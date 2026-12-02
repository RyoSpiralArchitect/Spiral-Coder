use super::*;

const SUITE: &str = "cargo test 2>&1";
const TARGET: &str = "cargo test --locked --test coupled_status -q";
const SOURCE: &str = "tests/coupled_status.rs";
const TASK: &str = "<observer_benchmark_plan>\nrequired_checks:\n- cargo test --locked --test coupled_status -q\n- cargo test --test unrelated\n</observer_benchmark_plan>";

#[test]
fn integration_probe_requires_a_current_target_and_an_exact_declared_test() {
    let mut failure = FailureFocus {
        check: "cargo test --locked -q".into(),
        path: "tests/report/main.rs".into(),
        diagnostic: "report failed".into(),
        observation: Observation::RepairAttempted,
        location: LocationEvidence::Current,
    };
    let probe = |failure: &FailureFocus, command: &str| {
        let focus = RecoveryFocus {
            pending: Some(failure.clone()),
            deferred: Vec::new(),
        };
        focus
            .integration_probe(&[command.into()], Some(&failure.check))
            .is_some()
    };
    const DECLARED: &str = "cargo test --locked --test report -q";
    assert!(probe(&failure, DECLARED));
    for command in [
        "cargo test --test reports",
        "cargo test --test report --no-run",
        "cargo test --test report -- --ignored",
        "cargo test --test report && cargo fmt",
    ] {
        assert!(!probe(&failure, command));
    }
    failure.location = LocationEvidence::LastConfirmed;
    assert!(!probe(&failure, DECLARED));
    failure.location = LocationEvidence::Current;
    failure.path = "tests/report/helper.rs".into();
    assert!(!probe(&failure, DECLARED));
    failure.path = "tests/report.rs".into();
    failure.check = "cargo test --lib".into();
    assert!(!probe(&failure, DECLARED));
}

#[test]
fn declared_integration_test_can_diagnose_a_failed_suite_after_repair() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path();
    let root = path.to_str().unwrap();
    std::fs::create_dir(path.join("tests")).unwrap();
    std::fs::write(path.join(SOURCE), "fn duplicate_request_id() {}\n").unwrap();
    let context = ExecVerificationContext::from_root(Some(SUITE), TASK);
    let mut focus = RecoveryFocus::default();
    let mut messages = vec![json!({"role":"user","content":TASK})];
    let mut observe = |tool: ToolCallData, content: String| {
        focus.record_result(&tool, &content, Some(root), Some(SUITE), &context);
        append(&mut messages, &tool, focus.tool_message(&tool, content));
    };
    observe(
        call("edit", "apply_diff", json!({"path":SOURCE})),
        format!("OK: applied 1/1 hunk(s) to '{SOURCE}'\n[auto-test] ✗ FAILED (exit 101)\nthread 'duplicate_request_id' (7) panicked at {SOURCE}:1:5:\nassertion failed: !output.status.success()"),
    );
    observe(
        call("read", "read_file", json!({"path":SOURCE})),
        format!("[{SOURCE}] (1 lines, 29 bytes)\nfn duplicate_request_id() {{}}"),
    );
    observe(
        call(
            "format",
            "exec",
            json!({"command":"cargo fmt --all","cwd":root}),
        ),
        exec_output("OK (exit_code: 0)", path),
    );
    assert!(focus.repaired() && focus.check_matches(SUITE));
    let args = json!({"command":TARGET,"cwd":root});
    let block =
        agent::advisory_observation::block(&messages, Some(SUITE), Some(root), "exec", &args);
    assert!(
        block.is_none(),
        "matching integration target was held: {block:?}"
    );
    let hint = agent::task_obligations::project_advisory(&messages, Some(SUITE), Some(root));
    assert!(hint
        .pending_recovery
        .iter()
        .any(|line| line.contains(TARGET) && line.contains("own successful recheck")));
    for wrong in [
        json!({"command":"cargo test --test unrelated","cwd":root}),
        json!({"command":TARGET,"cwd":path.join("tests")}),
        json!({"command":format!("{TARGET} --no-run"),"cwd":root}),
    ] {
        assert!(agent::advisory_observation::block(
            &messages,
            Some(SUITE),
            Some(root),
            "exec",
            &wrong
        )
        .is_some());
    }
    assert!(agent::advisory_observation::block(
        &messages[..3],
        Some(SUITE),
        Some(root),
        "exec",
        &args
    )
    .is_some());
    assert!(
        focus
            .integration_probe(&[TARGET.into(), SUITE.into()], Some(SUITE))
            .is_none(),
        "prioritize a required exact rerun"
    );
    assert!(focus
        .integration_probe(&[TARGET.into()], Some("cargo test --lib"))
        .is_none());

    let scoped = call("probe", "exec", args);
    let pass = exec_output("OK (exit_code: 0)", path);
    let mut target_failure = focus.clone();
    let failure = exec_output(
        &format!("FAILED (exit_code: 101)\nthread 'duplicate_request_id' (7) panicked at {SOURCE}:1:5:\nexpected duplicate ID to be rejected"),
        path,
    );
    target_failure.record_result(&scoped, &failure, Some(root), Some(SUITE), &context);
    assert!(target_failure.requires_read() && target_failure.check_matches(TARGET));
    assert!(target_failure.contains_check(SUITE));
    target_failure.record_result(&scoped, &pass, Some(root), Some(SUITE), &context);
    assert!(target_failure.check_matches(SUITE));

    focus.record_result(&scoped, &pass, Some(root), Some(SUITE), &context);
    append(&mut messages, &scoped, focus.tool_message(&scoped, pass));
    assert!(RecoveryFocus::from_messages(&messages, Some(root), Some(SUITE)).check_matches(SUITE));
    assert!(
        agent::advisory_observation::block(
            &messages,
            Some(SUITE),
            Some(root),
            "exec",
            &json!({"command":TARGET,"cwd":root})
        )
        .is_some(),
        "a passing probe does not loop"
    );
    let full = call("original", "exec", json!({"command":SUITE,"cwd":root}));
    let pass = exec_output("OK (exit_code: 0)", path);
    focus.record_result(&full, &pass, Some(root), Some(SUITE), &context);
    assert!(!focus.is_pending());
}
