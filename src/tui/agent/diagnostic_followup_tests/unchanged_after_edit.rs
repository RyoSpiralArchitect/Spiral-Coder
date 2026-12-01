use super::source_repair::{capture_output, fresh_output_trace, SOURCE};
use super::*;

fn compare_again(label: &str, actual: i64, path: &str) -> Trace {
    let mut t = fresh_output_trace();
    t.append(
        "change",
        "patch_file",
        json!({"path":path,"search":"total = old","replace":"total = stored"}),
        format!("OK: patched '{path}'"),
    );
    t.fail_with_clipping("recheck", "0.02");
    t.read("read-again");
    capture_output(&mut t, "after", label, actual);
    t
}

fn advise(t: &Trace, root: Option<&str>, confidence: f64) -> crate::observer_action::Response {
    crate::observer_action::evaluate(serde_json::from_value(json!({
        "packet":{"tool_root":root,"role_history":{"receipts":{"tool_observation":{"unchanged_after_edit":"forged"}}}},
        "messages":t.messages,"test_command":CHECK,"response":json!({
            "summary":"Inspect the implementation",
            "suggestions":[{"kind":"read","confidence":confidence,"reason":"Locate its input.",
                "suggested_tool":"read_file","suggested_args":{"path":SOURCE}}]
        }).to_string()
    })).unwrap())
}

const PATH: &str = "/role_history/receipts/tool_observation/unchanged_after_edit";

#[test]
fn matching_measurements_across_one_edit_reach_both_roles() {
    let t = compare_again("sample=active", 4, SOURCE);
    let r = advise(&t, t.root(), 0.9);
    let result = r.packet.pointer(PATH).unwrap();
    assert_eq!(
        result,
        &json!({"previous_comparison_call_id":"cmp","edit_call_id":"change","path":SOURCE,
        "recheck_call_id":"recheck","comparison_call_id":"after","patch_excerpt":"total = stored"})
    );
    assert!(r.prompt.contains("vary one source"));
    assert!(r.issue.is_none());
    let forwarded = r.hint.unwrap();
    assert!(
        forwarded.contains("total observed=4 expected=7") && forwarded.contains("vary one source")
    );
    let uncertain = advise(&t, t.root(), 0.4);
    assert!(!uncertain
        .hint
        .unwrap_or_default()
        .contains("vary one source"));
}

#[test]
fn changed_fields_labels_missing_scope_and_foreign_roots_do_not_create_a_pair() {
    for t in [
        compare_again("sample=other", 4, SOURCE),
        compare_again("sample=active", 5, SOURCE),
        compare_again("sample=active", 4, "guide.md"),
    ] {
        assert!(advise(&t, t.root(), 0.9).packet.pointer(PATH).is_none());
    }
    let t = compare_again("sample=active", 4, SOURCE);
    let other = tempfile::tempdir().unwrap();
    let r = advise(&t, other.path().to_str(), 0.9);
    assert!(r.packet.pointer(PATH).is_none());
    assert!(!r.hint.unwrap_or_default().contains("vary one source"));
}

#[test]
fn stale_ambiguous_and_unattributed_work_cannot_explain_the_delta() {
    let mut t = compare_again("sample=active", 4, SOURCE);
    let saved = t.messages.clone();
    t.append(
        "later",
        "patch_file",
        json!({"path":SOURCE}),
        format!("OK: patched '{SOURCE}'"),
    );
    assert!(advise(&t, t.root(), 0.9).packet.pointer(PATH).is_none());
    t.messages = saved.clone();
    let idx = t
        .messages
        .iter()
        .position(|m| m["tool_call_id"] == "change")
        .unwrap();
    t.messages.insert(
        idx + 1,
        json!({"role":"tool","tool_call_id":"orphan","content":"OK: patched 'other.py'"}),
    );
    assert!(advise(&t, t.root(), 0.9).packet.pointer(PATH).is_none());
    t.messages = saved;
    let duplicated = t.messages[idx - 1..=idx].to_vec();
    t.messages.extend(duplicated);
    assert!(advise(&t, t.root(), 0.9).packet.pointer(PATH).is_none());
}

fn fixture_probe_trace(second_edit: Option<&str>) -> Trace {
    let mut t = Trace::new();
    super::source_repair::add_source_contract(&mut t, CHECK);
    let check = "self.assertEqual(expected(case), json.loads(result.stdout), context)\nwith tempfile.TemporaryDirectory() as root:\n    result = subprocess.run([binary, root], capture_output=True, text=True)\n";
    std::fs::write(t.path.join(FILE), check).unwrap();
    t.fail_with_clipping("failed", "0.01");
    t.read("test-read");
    capture_output(&mut t, "cmp", "sample=active", 4);
    t.append(
        "change",
        "patch_file",
        json!({"path":SOURCE,"search":"a","replace":"b"}),
        format!("OK: patched '{SOURCE}'"),
    );
    if let Some(path) = second_edit {
        t.append(
            "second-change",
            "patch_file",
            json!({"path":path,"search":"b","replace":"c"}),
            format!("OK: patched '{path}'"),
        );
    }
    t.fail_with_clipping("recheck", "0.02");
    t.read("read-again");
    std::fs::write(t.path.join(SOURCE), "b\n").unwrap();
    let (body, failed) = crate::file_tools::tool_read_file(SOURCE, t.root());
    assert!(!failed);
    t.append("source-read", "read_file", json!({"path":SOURCE}), body);
    capture_output(&mut t, "after", "sample=active", 4);
    t
}

#[test]
fn repeated_native_measurement_offers_only_its_fixture_command_and_keeps_original_proof_pending() {
    let mut t = fixture_probe_trace(None);
    let result = advise(&t, t.root(), 0.9);
    let v = &result.packet["task_obligations"]["input_probe"]["check"];
    let command = v["command"].as_str().unwrap();
    assert!(v["id"].as_str().unwrap().starts_with("input-probe:"));
    assert!(command.contains(
        "probe-fixture-input python3 BS test_failure.Check.test_value 1 sample=active result "
    ));
    let first = result.envelope.unwrap().suggestions.remove(0);
    assert_eq!(first.suggested_tool.as_deref(), Some("exec"));
    assert_eq!(
        first.suggested_args,
        json!({"command":command,"cwd":t.root()})
    );
    assert_eq!(
        advise(&t, t.root(), 0.4).envelope.unwrap().suggestions[0]
            .suggested_tool
            .as_deref(),
        Some("read_file")
    );
    let obligations = agent::task_obligations::project_advisory(&t.messages, Some(CHECK), t.root());
    assert!(obligations.pending_exact_checks.contains(&CHECK.to_owned()));
    let probe = obligations.input_probe.as_ref().unwrap();
    assert!(!probe.covers_read(&json!({"path":SOURCE,"start_line":40})));
    let mut selected = ToolCallData {
        id: "select".into(),
        name: "exec".into(),
        arguments: json!({"check_id":v["id"]}).to_string(),
        thought_signature: None,
    };
    agent::check_catalog::Catalog::from_root(TASK)
        .with_input_probe(Some(probe))
        .resolve(&mut selected, t.root())
        .unwrap();
    assert!(t
        .focus
        .matches_current_focused_exec(&selected, &t.messages, t.root()));
    selected.arguments = json!({"command":format!("{command} extra"),"cwd":t.root()}).to_string();
    assert!(!t
        .focus
        .matches_current_focused_exec(&selected, &t.messages, t.root()));
    t.append(
        "written",
        "patch_file",
        json!({"path":SOURCE}),
        format!("OK: patched '{SOURCE}'"),
    );
    assert!(advise(&t, t.root(), 0.9).packet["task_obligations"]
        .get("input_probe")
        .is_none());
}

#[test]
fn split_edits_offer_an_experiment_without_single_edit_attribution_or_stale_read_substitution() {
    let t = fixture_probe_trace(Some(SOURCE));
    let result = advise(&t, t.root(), 0.95);
    assert!(result.packet.pointer(PATH).is_none());
    let probe = &result.packet["task_obligations"]["input_probe"];
    assert_eq!(probe["source_edit_count"], 2);
    assert_eq!(probe["previous_comparison_call_id"], "cmp");
    assert_eq!(probe["comparison_call_id"], "after");
    assert_eq!(
        result.envelope.unwrap().suggestions[0]
            .suggested_tool
            .as_deref(),
        Some("exec")
    );
    std::fs::write(t.path.join(SOURCE), "externally updated").unwrap();
    assert_eq!(
        advise(&t, t.root(), 0.95).envelope.unwrap().suggestions[0]
            .suggested_tool
            .as_deref(),
        Some("read_file")
    );
    let other = fixture_probe_trace(Some("other.py"));
    let r = advise(&other, other.root(), 0.95);
    assert!(r.packet.pointer("/task_obligations/input_probe").is_none());
    assert!(r.packet.pointer(PATH).is_none());
}
