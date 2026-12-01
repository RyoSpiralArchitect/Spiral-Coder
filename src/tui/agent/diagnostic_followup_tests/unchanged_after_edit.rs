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
