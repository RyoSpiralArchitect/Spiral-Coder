use super::*;
use crate::tui::agent;
use tempfile::TempDir;

const TASK: &str = "Repair a.rs and update the guide.\nAllowed paths only:\n- a.rs\n- guide.md";
const SOURCE: &str = "unchanged\nwrong\nblock\nend\n";
fn patch() -> Value {
    json!({"path":"a.rs","search":"wrong\nblock","replace":"right\nblock"})
}
fn snapshot() -> Value {
    json!({"version":2, "state":{"pending":{"path":"","location":"unknown","observation":"unlocalized","check":"cargo test","diagnostic":"compile failed"}}})
}
fn exchange(m: &mut Vec<Value>, id: &str, name: &str, args: Value, content: &str) {
    m.push(json!({"role":"assistant","content":"", "tool_calls":[{"id":id,"function":{"name":name,"arguments":args.to_string()}}]}));
    m.push(json!({"role":"tool","tool_call_id":id,"content":content,"recovery_focus":snapshot()}));
}
fn setup() -> (TempDir, Vec<Value>) {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.rs"), SOURCE).unwrap();
    let mut m = vec![crate::task_origin::user_message(
        TASK,
        crate::task_origin::MessageOrigin::User,
    )];
    exchange(
        &mut m,
        "mutation",
        "patch_file",
        json!({"path":"a.rs"}),
        "OK: patched 'a.rs'\n[auto-test] ✗ FAILED (exit 101)\nerror[E0774]: invalid derive",
    );
    let block=format!("GOVERNOR BLOCKED\ncwd: {}\n\n[Recovery Gate] stage=diagnose\nInspect the failure\n\ntool:\npatch_file\narguments:\n{}",root.path().display(),patch());
    exchange(&mut m, "held", "patch_file", patch(), &block);
    m.last_mut()
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("recovery_focus");
    (root, m)
}
fn read(m: &mut Vec<Value>, root: &Path, first: usize, last: usize) {
    let args = json!({"path":"a.rs","start_line":first,"end_line":last});
    let (result, failed) = crate::file_tools::read_range::execute_args(&args, root.to_str());
    assert!(!failed);
    exchange(m, "inspect", "read_file", args, &result);
}
fn view(m: &[Value], root: &Path) -> Value {
    json!(project(m, root.to_str().unwrap()))
}

#[test]
fn literal_proposal_returns_after_a_fresh_read_compaction_and_session_reload() {
    let (root, mut m) = setup();
    let pending = view(&m, root.path());
    assert_eq!(
        pending["suggested_args"],
        json!({"path":"a.rs","start_line":2,"end_line":3})
    );
    assert_eq!(pending["suggested_tool"], "read_file");
    assert!(!pending.to_string().contains("right"));
    read(&mut m, root.path(), 2, 3);
    for n in 0..60 {
        exchange(
            &mut m,
            &format!("search{n}"),
            "search_files",
            json!({"pattern":"todo"}),
            "[search_files: todo — 0 matches]",
        );
    }
    m.push(crate::task_origin::user_message(
        "Continue.",
        crate::task_origin::MessageOrigin::Runtime,
    ));
    agent::prune_old_tool_results(&mut m);
    agent::message_window::prune_message_window(&mut m);
    let session = crate::agent_session::AgentSession::new(None, None, None, None, m);
    let resumed: crate::agent_session::AgentSession =
        serde_json::from_slice(&serde_json::to_vec(&session).unwrap()).unwrap();
    let ready = view(&resumed.messages, root.path());
    assert_eq!(ready["suggested_args"], patch());
    assert_eq!(ready["confirming_read_call_id"], "inspect");
    assert_eq!(ready["proposal_call_id"], "held");
    assert_eq!(ready["failed_check"], "cargo test");
    assert_eq!(
        std::fs::read_to_string(root.path().join("a.rs")).unwrap(),
        SOURCE
    );
}

#[test]
fn different_or_ambiguous_source_and_superseding_work_do_not_revive_a_patch() {
    let (root, mut m) = setup();
    read(&mut m, root.path(), 1, 1);
    assert_eq!(view(&m, root.path())["suggested_tool"], "read_file");
    let dir = root.path().join("a.rs");
    for changed in [
        "different",
        "wrong\nblock\nwrong\nblock",
        &format!("{}wrong\nblock", "x".repeat(9000)),
    ] {
        std::fs::write(&dir, changed).unwrap();
        assert!(view(&m, root.path()).is_null());
    }
    std::fs::write(&dir, SOURCE).unwrap();
    for (tool, output) in [
        ("exec", "OK (exit_code: 0)"),
        ("patch_file", "OK: unchanged 'a.rs'"),
        ("done", "OK: blocked"),
        ("read_file", "REJECTED BY USER"),
    ] {
        let mut stale = m.clone();
        exchange(&mut stale, "barrier", tool, json!({"path":"a.rs"}), output);
        for i in 0..51 {
            exchange(
                &mut stale,
                &format!("later{i}"),
                "list_dir",
                json!({}),
                "[list_dir: .]",
            );
        }
        agent::message_window::prune_message_window(&mut stale);
        assert!(view(&stale, root.path()).is_null(), "{tool}");
    }
    m.push(json!({"role":"user","content":"Inspect another file"}));
    assert!(view(&m, root.path()).is_null());
}

#[test]
fn refusals_missing_correlations_scope_and_escaped_targets_never_offer_a_patch() {
    let (root, m) = setup();
    let mut wrong = m.clone();
    wrong[0]["content"] = json!("Repair only the guide.\nAllowed paths only:\n- guide.md");
    assert!(view(&wrong, root.path()).is_null());
    for (index, key, value) in [
        (4, "tool_call_id", json!("wrong")),
        (4, "content", json!("REJECTED BY USER")),
        (2, "recovery_focus", Value::Null),
    ] {
        let mut wrong = m.clone();
        wrong[index][key] = value;
        assert!(view(&wrong, root.path()).is_null());
    }
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("a.rs"), SOURCE).unwrap();
    assert!(view(&m, other.path()).is_null());
    #[cfg(unix)]
    {
        std::fs::remove_file(root.path().join("a.rs")).unwrap();
        std::os::unix::fs::symlink(other.path().join("a.rs"), root.path().join("a.rs")).unwrap();
        assert!(view(&m, root.path()).is_null());
    }
}

#[test]
fn only_a_new_matching_call_can_use_the_completed_diagnosis() {
    let (root, mut history) = setup();
    read(&mut history, root.path(), 2, 3);
    let focus = super::super::recovery_focus::native_snapshot(history.last().unwrap()).unwrap();
    let edits = agent::EditFailureMemory::default();
    let call = crate::streaming::ToolCallData {
        id: "retry".into(),
        name: "patch_file".into(),
        arguments: patch().to_string(),
        thought_signature: None,
    };
    let proposed = json!({"role":"assistant","tool_calls":[{"id":"retry","function":{"name":"patch_file","arguments":call.arguments}}]});
    history.push(proposed.clone());
    assert!(matches_retry(
        &history,
        &call,
        root.path().to_str(),
        &focus,
        &edits
    ));
    let mut changed = call.clone();
    changed.arguments =
        json!({"path":"a.rs","search":"wrong\nblock","replace":"other replacement"}).to_string();
    assert!(!matches_retry(
        &history,
        &changed,
        root.path().to_str(),
        &focus,
        &edits
    ));
    history.pop();
    history.truncate(5);
    history.push(proposed);
    assert!(!matches_retry(
        &history,
        &call,
        root.path().to_str(),
        &focus,
        &edits
    ));
}

#[test]
fn pruning_does_not_remove_a_newer_command_between_a_failure_and_a_proposal() {
    let (root, mut m) = setup();
    let proposal = m.split_off(3);
    exchange(
        &mut m,
        "different-check",
        "exec",
        json!({"command":"pwd"}),
        "OK (exit_code: 0)",
    );
    m.extend(proposal);
    for i in 0..60 {
        exchange(
            &mut m,
            &format!("later{i}"),
            "list_dir",
            json!({}),
            "[list_dir: .]",
        );
    }
    assert!(view(&m, root.path()).is_null());
    agent::message_window::prune_message_window(&mut m);
    assert!(view(&m, root.path()).is_null());
}

#[test]
fn an_identical_premature_retry_keeps_the_original_proposal_until_a_new_read() {
    let (root, mut m) = setup();
    let hold = m[4]["content"].as_str().unwrap().to_owned();
    exchange(&mut m, "premature", "patch_file", patch(), &hold);
    assert_eq!(view(&m, root.path())["proposal_call_id"], "held");
    assert_eq!(view(&m, root.path())["suggested_tool"], "read_file");
    read(&mut m, root.path(), 2, 3);
    assert_eq!(view(&m, root.path())["suggested_args"], patch());
    let mut different = patch();
    different["replace"] = json!("change of plan");
    let block = hold.replace(&patch().to_string(), &different.to_string());
    exchange(&mut m, "other", "patch_file", different, &block);
    assert!(view(&m, root.path()).is_null());
}

#[test]
fn whole_json_range_confirms_source_bytes_without_its_diagnostic_appendix() {
    let root = tempfile::tempdir().unwrap();
    let path = "catalog.json";
    let source = r#"{"cases":["猫"]}"#;
    std::fs::write(root.path().join(path), source).unwrap();
    let patch = json!({"path":path,"search":r#"["猫"]"#,"replace":r#"["猫","犬"]"#});
    let mut m = vec![crate::task_origin::user_message(
        "Repair the catalog.\nAllowed paths only:\n- catalog.json",
        crate::task_origin::MessageOrigin::User,
    )];
    exchange(
        &mut m,
        "mutation",
        "patch_file",
        json!({"path":path}),
        "OK: patched 'catalog.json'\n[auto-test] ✗ FAILED (exit 1)\nassertion failed",
    );
    let hold = format!("GOVERNOR BLOCKED\ncwd: {}\n\n[Recovery Gate] stage=diagnose\nInspect the failure\n\ntool:\npatch_file\narguments:\n{patch}", root.path().display());
    exchange(&mut m, "held", "patch_file", patch.clone(), &hold);
    let args = view(&m, root.path())["suggested_args"].clone();
    assert_eq!(args, json!({"path":path,"start_line":1,"end_line":1}));
    let (result, failed) = crate::file_tools::read_range::execute_args(&args, root.path().to_str());
    assert!(!failed && result.contains("\n[JSON append guidance — diagnostic only]"));
    exchange(&mut m, "inspect", "read_file", args, &result);
    let ready = view(&m, root.path());
    assert_eq!(ready["confirming_read_call_id"], "inspect");
    assert_eq!(ready["suggested_args"], patch);
    // An unrelated change keeps the original anchor but invalidates the full read.
    std::fs::write(root.path().join(path), r#"{"cases":["猫"],"other":1}"#).unwrap();
    assert_eq!(view(&m, root.path())["suggested_tool"], "read_file");
    std::fs::write(root.path().join(path), source).unwrap();
    for invalid in [
        format!("{result}unexpected tail"),
        result.replacen("(1 lines", "(01 lines", 1),
    ] {
        m.last_mut().unwrap()["content"] = json!(invalid);
        assert_eq!(view(&m, root.path())["suggested_tool"], "read_file");
    }
}

fn blocked_boundary_fixture() -> (TempDir, Vec<Value>) {
    let (root, mut m) = setup();
    m.truncate(1);
    let focus = json!({"version":2,"state":{"pending":{"path":"a.rs","location":"current","observation":"observed","check":"cargo test","diagnostic":"wrong result"}}});
    exchange(
        &mut m,
        "diff",
        "apply_diff",
        json!({"path":"a.rs","diff":"@@\n-old\n+new"}),
        "ERROR: no hunks applied (hunk 1: old block not found).",
    );
    m.last_mut().unwrap()["recovery_focus"] = focus.clone();
    let args = json!({"path":"a.rs","start_line":2,"end_line":3});
    let held = format!("GOVERNOR BLOCKED\ncwd: {}\n\n[Recovery Gate] stage=diagnose\nInspect the failure{}\n\ntool:\npatch_file\narguments:\n{}",root.path().display(),read_hint(&args),patch());
    exchange(&mut m, "held", "patch_file", patch(), &held);
    read(&mut m, root.path(), 2, 3);
    m.last_mut().unwrap()["recovery_focus"] = focus;
    let steps = "Apply the replacement `right\nblock` and run cargo test.";
    exchange(
        &mut m,
        "report",
        "done",
        json!({"next_steps":steps}),
        "OK: blocked",
    );
    m.last_mut().unwrap()["blocked_report"] =
        json!({"remaining_acceptance":["acceptance 1"],"next_steps":steps});
    (root, m)
}

#[test]
fn blocked_boundary_requires_a_fresh_held_patch_and_its_exact_source_read() {
    let (root, m) = blocked_boundary_fixture();
    let args = json!({"path":"a.rs","start_line":2,"end_line":3});
    let held = m[4]["content"].as_str().unwrap();
    let steps = m[8]["blocked_report"]["next_steps"].as_str().unwrap();
    let observe = |messages: &[Value], old: &[&str]| {
        blocked_patch_read(
            messages,
            root.path().to_str().unwrap(),
            &old.iter().map(|id| id.to_string()).collect(),
        )
    };
    assert_eq!(observe(&m, &[]).as_deref(), Some("inspect"));
    for authored in [
        format!("  {steps} \n"),
        format!("Expected total=9. {steps}"),
    ] {
        let mut normalized = m.clone();
        normalized[7]["tool_calls"][0]["function"]["arguments"] =
            json!(json!({"next_steps":authored}).to_string());
        // An accepted receipt can trim whitespace or remove a standalone
        // numeric claim, while preserving the authored replacement instruction.
        assert_eq!(observe(&normalized, &[]).as_deref(), Some("inspect"));
    }
    for stale in ["diff", "held", "inspect", "report"] {
        assert_eq!(observe(&m, &[stale]), None);
    }
    for (index, key, value) in [
        (2, "content", json!("OK: applied patch")),
        (4, "content", json!(held.replace(&read_hint(&args), ""))),
        (4, "content", json!("REJECTED BY USER")),
        (6, "tool_call_id", json!("held")),
        (
            6,
            "content",
            json!("[a.rs] (4 lines, 26 bytes)\nwrong\nblock\n"),
        ),
        (6, "recovery_focus", Value::Null),
        (8, "content", json!("OK: completed")),
        (
            8,
            "blocked_report",
            json!({"remaining_acceptance":["acceptance 1"],"next_steps":"Update only the guide."}),
        ),
    ] {
        let mut invalid = m.clone();
        invalid[index][key] = value;
        assert_eq!(observe(&invalid, &[]), None, "{index} {key}");
    }
    let mut broad = m.clone();
    let broader = json!({"path":"a.rs","start_line":1,"end_line":4});
    let (body, _) = crate::file_tools::read_range::execute_args(&broader, root.path().to_str());
    broad[5]["tool_calls"][0]["function"]["arguments"] = json!(broader.to_string());
    broad[6]["content"] = json!(body);
    assert_eq!(observe(&broad, &[]), None);
    let mut reprised = m.clone();
    let mut second = m[3..5].to_vec();
    second[0]["tool_calls"][0]["id"] = json!("held");
    reprised.splice(1..1, second);
    assert_eq!(observe(&reprised, &[]), None);
    let mut multi = m.clone();
    multi[5]["tool_calls"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"sibling","function":{"name":"read_file","arguments":"{}"}}));
    assert_eq!(observe(&multi, &[]), None);
    for source in ["wrong\nblock\nwrong\nblock\n", "different\n"] {
        std::fs::write(root.path().join("a.rs"), source).unwrap();
        assert_eq!(observe(&m, &[]), None);
    }
}

#[test]
fn overlapping_search_blocks_cannot_identify_one_diagnostic_window() {
    let patch: Patch = serde_json::from_value(json!({
        "path":"a.rs","search":"row\nrow\n","replace":"new\n"
    }))
    .unwrap();
    assert_eq!(patch.anchor_lines("row\nrow\n"), Some((1, 2)));
    assert_eq!(patch.anchor_lines("row\nrow\nrow\n"), None);
}

#[test]
fn malformed_resumed_evidence_keeps_fix_only_for_its_confirmed_patch() {
    use crate::tui::agent::{RecoveryGovernor, RecoveryStage};
    let (root, mut messages) = blocked_boundary_fixture();
    let restart = crate::task_origin::user_message(
        format!("{}\nFresh round", crate::task_origin::ITERATION_ALLOWANCE),
        crate::task_origin::MessageOrigin::Runtime,
    );
    messages.push(restart);
    let check = |m: &[Value], args: Value, active_check: &str| {
        let call = crate::streaming::ToolCallData {
            id: "new-patch".into(),
            name: "patch_file".into(),
            arguments: args.to_string(),
            thought_signature: None,
        };
        let mut result = messages[6].clone();
        result["recovery_focus"]["state"]["pending"]["check"] = json!(active_check);
        let mut recovery = RecoveryGovernor {
            stage: Some(RecoveryStage::Fix),
            focus: super::super::recovery_focus::native_snapshot(&result).unwrap(),
            ..Default::default()
        };
        recovery.on_evidence_rejection(&call, m, root.path().to_str());
        recovery.stage.unwrap()
    };
    assert_eq!(check(&messages, patch(), "cargo test"), RecoveryStage::Fix);
    assert_eq!(
        check(&messages, patch(), "cargo test other"),
        RecoveryStage::Diagnose
    );
    for field in ["path", "search", "replace"] {
        let mut changed = patch();
        changed[field] = json!("other");
        assert_eq!(
            check(&messages, changed, "cargo test"),
            RecoveryStage::Diagnose,
            "{field}"
        );
    }
    let mut refused = messages.clone();
    let mut barrier = vec![];
    exchange(
        &mut barrier,
        "denied",
        "exec",
        json!({"command":"foo"}),
        "REJECTED BY USER",
    );
    refused.splice(1..1, barrier.clone());
    assert_eq!(
        check(&refused, patch(), "cargo test"),
        RecoveryStage::Diagnose
    );
    let mut awaiting = messages.clone();
    barrier[1]["content"] = json!("Awaiting approval");
    awaiting.extend(barrier);
    assert_eq!(
        check(&awaiting, patch(), "cargo test"),
        RecoveryStage::Diagnose
    );
    let mut new_task = messages.clone();
    new_task.last_mut().unwrap()["origin"] = json!("user");
    assert_eq!(
        check(&new_task, patch(), "cargo test"),
        RecoveryStage::Diagnose
    );
    let mut stale = messages.clone();
    exchange(
        &mut stale,
        "later",
        "exec",
        json!({"command":"cargo check"}),
        "OK (exit_code: 0)",
    );
    assert_eq!(
        check(&stale, patch(), "cargo test"),
        RecoveryStage::Diagnose
    );
    let mut rejected = messages.clone();
    rejected[8]["content"] = json!("GOVERNOR BLOCKED");
    assert!(resumed_patch_read(
        &rejected,
        root.path().to_str().unwrap(),
        &crate::streaming::ToolCallData {
            id: "retry".into(),
            name: "patch_file".into(),
            arguments: patch().to_string(),
            thought_signature: None
        }
    )
    .is_none());
    for source in ["changed\n", "wrong\nblock\nwrong\nblock\n"] {
        std::fs::write(root.path().join("a.rs"), source).unwrap();
        assert_eq!(
            check(&messages, patch(), "cargo test"),
            RecoveryStage::Diagnose
        );
    }
}
