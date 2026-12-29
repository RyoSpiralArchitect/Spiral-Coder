use super::*;

fn repository_spec_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(".spiral-coder/tui_replay.json")
}

#[test]
fn empty_effective_replay_checks_are_rejected_during_load_and_execution() {
    use clap::Parser;
    let source = load_spec(&repository_spec_path()).unwrap();
    let mut raw = serde_json::to_value(&source.cases[0]).unwrap();
    raw["replay"] = serde_json::json!({"checks":raw["checks"].clone()});
    for omitted in [false, true] {
        raw["checks"] = serde_json::json!([]);
        if omitted {
            raw.as_object_mut().unwrap().remove("checks");
        }
        let case: TuiReplayCase = serde_json::from_value(raw.clone()).unwrap();
        let root = tempfile::tempdir().unwrap();
        let spec_path = root.path().join("invalid.json");
        std::fs::write(
            &spec_path,
            serde_json::json!({"version":1,"cases":[raw.clone()]}).to_string(),
        )
        .unwrap();
        let load_error = load_spec(&spec_path).unwrap_err().to_string();
        assert!(load_error.contains(&case.id));
        assert!(load_error.contains("top-level checks"));
        let common =
            crate::CommonArgs::try_parse_from(["spiral-coder", "--provider", "openai"]).unwrap();
        let output = root.path().join("reports");
        let error = run_case(
            0,
            &common,
            &TuiReplayDefaults::default(),
            &case,
            &root.path().join("replay.json"),
            root.path(),
            &output,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("top-level checks"));
        assert!(
            !output.exists(),
            "invalid cases are rejected before artifacts are produced"
        );
    }
}

#[test]
fn existing_repository_replay_cases_remain_executable() {
    let spec_path = repository_spec_path();
    let spec = load_spec(&spec_path).unwrap();
    assert!(!spec.cases.is_empty());
    let output = tempfile::tempdir().unwrap();
    let report = replay_spec_for_test(
        &spec_path,
        Path::new(env!("CARGO_MANIFEST_DIR")),
        output.path(),
    )
    .unwrap();
    assert_eq!(report.summary.total, spec.cases.len());
    assert_eq!(report.summary.failed, 0);
    assert_eq!(report.summary.passed, spec.cases.len());
}

#[test]
fn replay_reports_the_native_patch_preview_without_admitting_a_tool() {
    use crate::work_budget::{Cue, ObserverSignal, PatchPreview};
    let mut spec = load_spec(&repository_spec_path()).unwrap();
    let template = spec
        .cases
        .iter()
        .find(|c| c.id == "observer-contrast-checks-patch-against-complete-read")
        .unwrap()
        .clone();
    let variants = [
        (
            "mismatch",
            "stale heading",
            "beta",
            Some(PatchPreview::Mismatch),
            Cue::Remind,
        ),
        ("rejected", "alpha", "alpha", None, Cue::Normal),
        (
            "noop",
            "alpha",
            "alpha",
            Some(PatchPreview::Unchanged),
            Cue::Remind,
        ),
        (
            "changes",
            "alpha",
            "beta",
            Some(PatchPreview::Changes),
            Cue::Normal,
        ),
    ];
    spec.cases = variants
        .iter()
        .map(|(id, search, replace, preview, _)| {
            let mut case = template.clone();
            case.id = id.to_string();
            let proposal = &mut case.observer_response["suggestions"][0];
            if *id == "noop" {
                proposal["suggested_tool"] = serde_json::json!("apply_diff");
                proposal["suggested_args"] = serde_json::json!({
                    "path":"sample.txt", "diff":format!("@@\n-{search}\n+{replace}\n")
                });
            } else {
                proposal["suggested_args"]["search"] = serde_json::json!(search);
                proposal["suggested_args"]["replace"] = serde_json::json!(replace);
            }
            case.checks = vec![
                TuiReplayCheck::SuggestionParsed,
                if preview.is_some() {
                    TuiReplayCheck::HintQueued
                } else {
                    TuiReplayCheck::HintNotQueued
                },
            ];
            case
        })
        .collect();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("replay.json");
    std::fs::write(&path, serde_json::to_string(&spec).unwrap()).unwrap();
    let report = replay_spec_for_test(&path, root.path(), &root.path().join("out")).unwrap();
    assert_eq!(report.summary.passed, variants.len());
    for (case, (id, _, _, preview, next)) in report.cases.iter().zip(variants) {
        assert_eq!(case.id, id);
        // Identical patch_file text enters existing action repair. A valid
        // diff can independently preview as leaving the full text unchanged.
        if preview.is_none() {
            assert!(case.artifacts.observer_repair_prompt_path.is_some());
            assert!(case.metrics.observer_signal.is_none());
            continue;
        }
        let signal = case.metrics.observer_signal.unwrap();
        assert_eq!(
            signal,
            ObserverSignal {
                patch_preview: preview,
                ..Default::default()
            }
        );
        assert_eq!(signal.next_cue(), next);
    }
    assert!(!root.path().join("sample.txt").exists());
}

#[test]
fn invalid_check_diagnostics_include_valid_shapes_without_accepting_the_case() {
    let source = load_spec(&repository_spec_path()).unwrap();
    for invalid in [
        serde_json::json!({"kind":"replay_sensitive"}),
        serde_json::json!({"kind":"target_message_contains"}),
    ] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("invalid.json");
        let mut case = serde_json::to_value(&source.cases[0]).unwrap();
        case["checks"] = serde_json::json!([invalid]);
        std::fs::write(
            &path,
            serde_json::json!({"version":1,"cases":[case]}).to_string(),
        )
        .unwrap();
        let error = load_spec(&path).unwrap_err().to_string();
        assert!(error.contains("unknown variant") || error.contains("missing field `value`"));
        let examples = error
            .lines()
            .find_map(|line| line.strip_prefix("Error: tui-replay valid top-level checks shapes: "))
            .unwrap();
        let checks: Vec<TuiReplayCheck> = serde_json::from_str(examples).unwrap();
        assert_eq!(checks.len(), 6);
        assert!(
            matches!(&checks[5], TuiReplayCheck::TargetMessageContains { value } if value == "coder-0")
        );
        assert!(error.contains("not source-file content"));
        assert!(error.contains("do not remove failing assertions"));
    }
}

#[test]
fn failed_observer_parse_diagnostic_names_input_and_preserves_failed_assertion() {
    let mut spec = load_spec(&repository_spec_path()).unwrap();
    spec.cases.truncate(1);
    spec.cases[0].observer_response = serde_json::json!({"suggestions":[{"kind":"replay"}]});
    spec.cases[0].checks = vec![TuiReplayCheck::SuggestionParsed];
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("replay.json");
    std::fs::write(&path, serde_json::to_string(&spec).unwrap()).unwrap();
    let report = replay_spec_for_test(&path, root.path(), &root.path().join("reports")).unwrap();
    assert_eq!(report.summary.failed, 1);
    let diagnostic = diagnostics::failed_report(&report);
    for expected in [
        path.to_str().unwrap(),
        "suggestion_parsed=false",
        "observer_response",
        "unknown variant `replay`",
        "`edit`",
        "`verify`",
    ] {
        assert!(diagnostic.contains(expected), "{diagnostic}");
    }
    assert_eq!(
        load_spec(&path).unwrap().cases[0].observer_response,
        spec.cases[0].observer_response
    );
}

#[test]
fn failed_replay_reports_actual_checks_and_bounds_model_supplied_labels() {
    let mut spec = load_spec(&repository_spec_path()).unwrap();
    spec.cases.truncate(1);
    spec.cases[0].observer_response = serde_json::json!({
        "summary":"Inspect the requested target", "quickest_check":"read_file(path=src/target.rs)"
    });
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("case.json");
    std::fs::write(&path, serde_json::to_string(&spec).unwrap()).unwrap();
    let mut report =
        replay_spec_for_test(&path, root.path(), &root.path().join("reports")).unwrap();
    assert_eq!(report.summary.failed, 1);
    let diagnostic = diagnostics::failed_report(&report);
    assert!(diagnostic.contains("\"check\":\"hint_queued\""));
    assert!(diagnostic.contains("hint_queued=false"));
    assert!(diagnostic.contains("quickest_check alone does not queue a hint"));
    assert!(diagnostic.contains(&report.out_dir.join("report.json").display().to_string()));

    report.cases[0].id = "case\n".repeat(100);
    report.cases[0].checks = (0..100)
        .map(|_| TuiReplayCheckResult {
            label: "失敗\n".repeat(500),
            ok: false,
            detail: "detail\n".repeat(500),
        })
        .collect();
    let diagnostic = diagnostics::failed_report(&report);
    let records = diagnostic
        .lines()
        .filter_map(|line| line.strip_prefix("Error: tui-replay {"));
    assert_eq!(records.count(), 8);
    assert!(diagnostic.contains("92 additional failed checks"));
    assert!(diagnostic.chars().count() < 7000);
}

#[test]
fn target_inference_requires_failure_like_assistant_and_selector_cannot_use_user() {
    let mut spec = load_spec(&repository_spec_path()).unwrap();
    spec.cases.truncate(1);
    let case = &mut spec.cases[0];
    case.coder_messages.truncate(1);
    case.checks = vec![TuiReplayCheck::TargetMessageContains {
        value: "coder-1".to_string(),
    }];
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("replay.json");
    let replay = |spec: &TuiReplaySpec| {
        std::fs::write(&path, serde_json::to_string(spec).unwrap()).unwrap();
        replay_spec_for_test(&path, root.path(), &root.path().join("reports"))
    };
    let error = replay(&spec).unwrap_err().to_string();
    assert!(error.contains(r#""roles":{"assistant":0,"tool":0,"user":1}"#));
    assert!(error.contains("completed failure-like assistant"));
    assert!(error.contains("target_message_contains.value cannot create or select a target"));
    spec.cases[0].coder_messages.push(TuiReplayMessage {
        role: TuiReplayMessageRole::Assistant,
        content: "[GOVERNOR BLOCK]\nMissing <think>".to_string(),
    });
    assert_eq!(replay(&spec).unwrap().summary.passed, 1);
    spec.cases[0].coder_messages.push(TuiReplayMessage {
        role: TuiReplayMessageRole::Assistant,
        content: "Continuing normally".to_string(),
    });
    assert!(replay(&spec)
        .unwrap_err()
        .to_string()
        .contains("last nonempty assistant must be failure-like"));
    spec.cases[0].selector = Some("msg:coder-1".to_string());
    assert_eq!(replay(&spec).unwrap().summary.passed, 1);
    spec.cases[0].selector = Some("msg:coder-0".to_string());
    assert!(replay(&spec)
        .unwrap_err()
        .to_string()
        .contains("not a completed coder assistant message"));
}

#[test]
fn syntax_failure_preserves_bounded_source_lines_without_writing_the_fixture() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("broken.json");
    let source = "{\n  \"version\": 1,\n  \"cases\": []\n}\n{\n  \"id\": \"accidentally appended case\"\n}\n";
    std::fs::write(&path, source).unwrap();
    let error = load_spec(&path).unwrap_err().to_string();
    assert!(error.contains("trailing characters at line 5 column 1"));
    let lines: Vec<Value> = error
        .lines()
        .filter_map(|line| {
            line.strip_prefix("Error: tui-replay source ")
                .and_then(|data| serde_json::from_str(data).ok())
        })
        .collect();
    assert!(lines.contains(&serde_json::json!({"line":4,"text":"}"})));
    assert!(lines.contains(&serde_json::json!({"line":5,"text":"{"})));
    assert!(lines.len() <= 4);
    assert!(error.contains("Preserve surrounding JSON delimiters and existing cases"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
}

#[test]
fn target_mismatch_reports_selected_id_and_selector_repair_preserves_the_assertion() {
    let mut spec = load_spec(&repository_spec_path()).unwrap();
    spec.cases.truncate(1);
    let case = &mut spec.cases[0];
    case.coder_messages = vec![
        TuiReplayMessage {
            role: TuiReplayMessageRole::User,
            content: case.prompt.clone(),
        },
        TuiReplayMessage {
            role: TuiReplayMessageRole::Assistant,
            content: "[GOVERNOR BLOCK] Missing <plan>".into(),
        },
        TuiReplayMessage {
            role: TuiReplayMessageRole::Assistant,
            content: "[error] second attempted repair failed".into(),
        },
    ];
    case.checks = vec![TuiReplayCheck::TargetMessageContains {
        value: "coder-1".into(),
    }];
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("case.json");
    let replay = |spec: &TuiReplaySpec| {
        std::fs::write(&path, serde_json::to_string(spec).unwrap()).unwrap();
        replay_spec_for_test(&path, root.path(), &root.path().join("reports")).unwrap()
    };
    let failed = replay(&spec);
    assert_eq!(failed.summary.failed, 1);
    let detail: Value = serde_json::from_str(&failed.cases[0].checks[0].detail).unwrap();
    assert_eq!(
        detail,
        serde_json::json!({"matched":false,"selected_message_id":"coder-2","expected_id_fragment":"coder-1"})
    );
    let diagnostic = diagnostics::failed_report(&failed);
    assert!(diagnostic.contains("coder-2") && diagnostic.contains("coder-1"));
    assert!(diagnostic.contains("not the case ID or source-file text"));
    spec.cases[0].selector = Some("msg:coder-1".into());
    let passed = replay(&spec);
    assert_eq!(passed.summary.passed, 1);
    assert_eq!(
        passed.cases[0].checks[0].label,
        failed.cases[0].checks[0].label
    );
}

#[test]
fn observer_contract_feedback_names_missing_tool_in_the_failed_check() {
    let mut spec = load_spec(&repository_spec_path()).unwrap();
    spec.cases.truncate(1);
    spec.cases[0].observer_response = serde_json::json!({
        "summary":"Verify the current change.",
        "suggestions":[{"kind":"verify","confidence":0.95,"reason":"check","suggested_args":{"command":"cargo test"}}]
    });
    spec.cases[0].checks = vec![TuiReplayCheck::SuggestionParsed, TuiReplayCheck::HintQueued];
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("replay.json");
    let source = serde_json::to_string(&spec).unwrap();
    std::fs::write(&path, &source).unwrap();
    let report = replay_spec_for_test(&path, root.path(), &root.path().join("reports")).unwrap();
    assert_eq!(report.summary.failed, 1);
    assert!(report.cases[0].checks[0].ok);
    assert!(report.cases[0].checks[1]
        .detail
        .contains("suggested_tool is required for kind=verify"));
    let first = diagnostics::failed_report(&report)
        .lines()
        .nth(1)
        .unwrap()
        .to_string();
    assert!(
        first.contains("suggested_tool"),
        "keep the cause inside short error digests"
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), source);
}

#[test]
fn observer_contract_feedback_uses_the_actual_kind_parser() {
    let mut spec = load_spec(&repository_spec_path()).unwrap();
    spec.cases.truncate(1);
    spec.cases[0].observer_response = serde_json::json!({
        "summary":"Read the affected file.",
        "suggestions":[{"kind":"hint_queued","confidence":0.95,"reason":"read","suggested_tool":"read_file","suggested_args":{"path":"src/lib.rs"}}]
    });
    spec.cases[0].checks = vec![TuiReplayCheck::SuggestionParsed];
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("replay.json");
    std::fs::write(&path, serde_json::to_string(&spec).unwrap()).unwrap();
    let report = replay_spec_for_test(&path, root.path(), &root.path().join("reports")).unwrap();
    assert_eq!(report.summary.failed, 1);
    let detail = &report.cases[0].checks[0].detail;
    assert!(detail.contains("unknown variant `hint_queued`"));
    assert!(detail.contains("`edit`") && detail.contains("`verify`"));
    assert!(diagnostics::failed_report(&report)
        .lines()
        .nth(1)
        .unwrap()
        .contains("hint_queued"));
}
