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
        diagnostic: "error: test failed, to rerun pass `--test report` | report failed".into(),
        observation: Observation::RepairAttempted,
        location: LocationEvidence::Current,
    };
    let probe = |failure: &FailureFocus, command: &str| {
        let focus = RecoveryFocus {
            pending: Some(failure.clone()),
            deferred: Vec::new(),
        };
        focus
            .integration_probe(&[command.into()], Some(&failure.check), &[])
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
    failure.path = "tests/common.rs".into();
    assert!(probe(&failure, DECLARED));
    assert!(!probe(&failure, "cargo test --test common"));
    failure.diagnostic = "thread 'report' panicked at tests/common.rs:1:1:".into();
    assert!(!probe(&failure, "cargo test --test common"));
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
        format!("OK: applied 1/1 hunk(s) to '{SOURCE}'\n[auto-test] ✗ FAILED (exit 101)\nthread 'duplicate_request_id' (7) panicked at {SOURCE}:1:5:\nassertion failed: !output.status.success()\nerror: test failed, to rerun pass `--test coupled_status`"),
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
    let observer = |args: Value, history: &[Value]| {
        let raw = json!({"suggestions":[{"kind":"verify","confidence":0.95,"suggested_tool":"exec","suggested_args":args}]});
        crate::observer_action::resolve_advice(
            &raw.to_string(),
            history,
            Some(SUITE),
            Some(root),
            None,
        )
        .issue
    };
    assert_eq!(observer(args.clone(), &messages), None);
    assert_eq!(
        observer(json!({"command":TARGET,"cwd":"./"}), &messages),
        None
    );
    assert!(observer(
        json!({"command":"cargo test --test unrelated","cwd":root}),
        &messages
    )
    .is_some());
    #[cfg(unix)]
    {
        let other = tempfile::tempdir().unwrap();
        let alias = other.path().join("alias");
        std::os::unix::fs::symlink(path, &alias).unwrap();
        assert_eq!(
            observer(json!({"command":TARGET,"cwd":alias}), &messages),
            None
        );
    }
    let mut interrupted = messages.clone();
    let bad_read = call("unrelated-read", "read_file", json!({"path":"missing.rs"}));
    append(
        &mut interrupted,
        &bad_read,
        focus.tool_message(
            &bad_read,
            "ERROR reading 'missing.rs': file not found".into(),
        ),
    );
    assert!(
        !agent::task_obligations::project_advisory(&interrupted, Some(SUITE), Some(root))
            .pending_recovery
            .iter()
            .any(|hint| hint.contains("own successful recheck"))
    );
    assert!(observer(args.clone(), &interrupted).is_some());
    let mut expected_absence = interrupted.clone();
    expected_absence.last_mut().unwrap()["recovery_focus"]["absent_declared_artifact"] =
        json!(true);
    assert!(
        agent::task_obligations::project_advisory(&expected_absence, Some(SUITE), Some(root))
            .pending_recovery
            .iter()
            .any(|hint| hint.contains("own successful recheck"))
    );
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
            .integration_probe(&[TARGET.into(), SUITE.into()], Some(SUITE), &messages)
            .is_none(),
        "prioritize a required exact rerun"
    );
    assert!(focus
        .integration_probe(&[TARGET.into()], Some("cargo test --lib"), &messages)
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
    assert!(observer(json!({"command":TARGET,"cwd":root}), &messages).is_some());
    assert!(observer(
        json!({"command":"cargo test --test unrelated","cwd":root}),
        &messages
    )
    .is_some());
    assert_eq!(
        observer(json!({"command":SUITE,"cwd":root}), &messages),
        None
    );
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

#[test]
fn legacy_panic_needs_a_correlated_test_declaration_in_the_target() {
    let path = "tests/support.rs";
    let diagnostic = "thread 'cli_behavior' (7) panicked at tests/support.rs:2:1:";
    let failure = FailureFocus {
        path: path.into(),
        check: SUITE.into(),
        diagnostic: diagnostic.into(),
        observation: Observation::RepairAttempted,
        location: LocationEvidence::Current,
    };
    let focus = RecoveryFocus {
        pending: Some(failure),
        deferred: Vec::new(),
    };
    let target = vec!["cargo test --test support".into()];
    let probe = |source: &str, manifest: &str| {
        let read = call("receipt", "read_file", json!({"path":path}));
        let text = format!(
            "[{path}] ({} lines, {} bytes)\n{source}",
            source.lines().count(),
            source.len()
        );
        let mut history = Vec::new();
        let manifest_read = call("manifest", "read_file", json!({"path":"Cargo.toml"}));
        let text_manifest = format!(
            "[Cargo.toml] ({} lines, {} bytes)\n{manifest}",
            manifest.lines().count(),
            manifest.len()
        );
        append(
            &mut history,
            &manifest_read,
            focus.tool_message(&manifest_read, text_manifest),
        );
        append(&mut history, &read, focus.tool_message(&read, text));
        focus
            .integration_probe(&target, Some(SUITE), &history)
            .is_some()
    };
    let conventional = "[package]\nname = 'crate'\nedition = '2021'\n";
    let matched = "#[test]\nfn cli_behavior() {}\n";
    assert!(!probe("fn assert_cli() {}\n", conventional));
    assert!(!probe("#[test]\nfn other_test() {}\n", conventional));
    assert!(probe(matched, conventional));
    for sections in [
        "autotests = false\n",
        "[[test]]\nname='cli'\npath='tests/support.rs'\n",
        "[workspace]\n",
    ] {
        assert!(!probe(matched, &format!("{conventional}{sections}")));
    }

    let mut conflict = focus;
    let f = conflict.pending.as_mut().unwrap();
    f.diagnostic = super::super::recovery_integration::suite_diagnostic(
        SUITE, "error: test failed, to rerun pass `--test cli`\nerror: test failed, to rerun pass `--test support`", diagnostic.into());
    assert!(conflict
        .integration_probe(&target, Some(SUITE), &[])
        .is_none());
}
