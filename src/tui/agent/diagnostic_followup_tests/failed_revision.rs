use super::source_repair::{add_source_contract, capture_output, SOURCE};
use super::*;

const OLD: &str = "def total():\n    return stored\n";
const NEW: &str = "def total():\n    return pending\n";

fn trace(with_measurement: bool) -> Trace {
    let mut t = Trace::new();
    add_source_contract(&mut t, CHECK);
    std::fs::write(
        t.path.join(FILE),
        "self.assertEqual(expected(case), json.loads(result.stdout), context)\n",
    )
    .unwrap();
    std::fs::write(t.path.join(SOURCE), OLD).unwrap();
    let (body, failed) = crate::file_tools::tool_read_file(SOURCE, t.root());
    assert!(!failed);
    t.append("old-source", "read_file", json!({"path":SOURCE}), body);
    t.fail_with_clipping("original-failure", "0.01");
    t.read("test-read");
    if with_measurement {
        capture_output(&mut t, "prior-numbers", "sample=active", 4);
    }
    patch(&mut t, "try", OLD, NEW);
    t
}

fn patch(t: &mut Trace, id: &str, before: &str, after: &str) {
    let (out, failed) = crate::file_tools::tool_patch_file(SOURCE, before, after, t.root());
    assert!(!failed, "{out}");
    let number = |s: &str| agent::verification::fmt_hash(agent::verification::hash_text(s));
    t.append(
        id,
        "patch_file",
        json!({"path":SOURCE,"search":before,"replace":after}),
        format!(
            "{out}\n[hash] before={} after={}",
            number(before),
            number(after)
        ),
    );
}

fn view(
    t: &Trace,
) -> Option<agent::context_compaction::role_memory::failed_revision::FailedRevision> {
    agent::task_obligations::project_advisory(&t.messages, Some(CHECK), t.root())
        .prior_failed_revision
}

#[test]
fn prior_input_and_fields_reach_a_prospective_rollback_and_a_recorded_restore() {
    let mut t = trace(true);
    let note = view(&t).unwrap();
    let receipt = serde_json::to_value(&note).unwrap();
    assert_eq!(
        receipt["failure"]["measurement"],
        json!({"call_id":"prior-numbers","input":"sample=active","fields":{"total":{"observed":4,"target":7}}})
    );
    assert_eq!(receipt["source_call_id"], "old-source");
    assert_eq!(
        receipt["failure"]["exact_failure_call_id"],
        "original-failure"
    );
    assert_eq!(receipt["prior_line"], 2);
    assert_eq!(receipt["prior_excerpt"], "return stored");
    let revert = json!({"path":SOURCE,"search":NEW,"replace":OLD});
    assert!(note
        .handoff("patch_file", &revert, t.root())
        .unwrap()
        .contains(
            "On that version, prior-numbers for sample=active measured total observed=4 expected=7"
        ));
    assert!(note
        .handoff(
            "write_file",
            &json!({"path":SOURCE,"content":OLD}),
            t.root()
        )
        .is_some());
    assert!(note
        .handoff(
            "apply_diff",
            &json!({"path":SOURCE,"diff":"@@\n-    return pending\n+    return stored"}),
            t.root()
        )
        .is_some());
    for args in [
        json!({"path":SOURCE,"search":NEW,"replace":"another approach\n"}),
        json!({"path":SOURCE,"search":NEW,"replace":OLD.trim_end()}),
        json!({"path":"other.py","search":NEW,"replace":OLD}),
    ] {
        assert!(note.handoff("patch_file", &args, t.root()).is_none());
    }
    let coder = agent::task_obligations::prompt(&t.messages, Some(CHECK), t.root()).unwrap();
    assert!(coder.contains("prior_failed_revision") && coder.contains("prior-numbers"));
    patch(&mut t, "actual-revert", NEW, OLD);
    let restored = serde_json::to_value(view(&t).unwrap()).unwrap();
    assert_eq!(restored["restored_by"], "actual-revert");
    assert_eq!(restored["source_sha256"], receipt["source_sha256"]);
}

#[test]
fn clipped_prior_failure_and_later_numbers_keep_their_own_calls() {
    let mut t = trace(false);
    t.fail_with_clipping("next-failure", "0.02");
    t.read("next-read");
    capture_output(&mut t, "later-numbers", "sample=changed", 9);
    let r = serde_json::to_value(view(&t).unwrap()).unwrap();
    assert_eq!(r["failure"]["exact_failure_call_id"], "original-failure");
    assert!(r["failure"].get("measurement").is_none());
    assert_eq!(r["later_measurement"]["call_id"], "later-numbers");
    assert_eq!(r["later_measurement"]["fields"]["total"]["observed"], 9);
    assert!(view(&t)
        .unwrap()
        .handoff("read_file", &json!({"path":SOURCE}), t.root())
        .unwrap()
        .contains("separate later comparison"));
}

#[test]
fn a_fresh_failure_offers_a_comparison_before_undo_and_keeps_both_inputs_after_capture() {
    let mut t = trace(true);
    let revert = json!({"path":SOURCE,"search":NEW,"replace":OLD});
    let response = |t: &Trace, args: &Value, confidence: f64| {
        let raw = json!({"suggestions":[{"kind":"edit","confidence":confidence,
            "reason":"Restore the previous branch.","suggested_tool":"patch_file","suggested_args":args}]}).to_string();
        crate::observer_action::resolve_advice(&raw, &t.messages, Some(CHECK), t.root(), Some(12))
    };
    t.fail_with_clipping("new-failure", "0.02");
    assert!(view(&t).unwrap().post_edit_comparison.is_none());
    t.read("new-read");
    let pending = view(&t).unwrap().post_edit_comparison.unwrap();
    assert_eq!(pending.failure_call_id, "new-failure");
    assert_eq!(pending.check_id, json!(t.view())["comparison_check_id"]);
    let revision = view(&t).unwrap();
    assert!(revision.covers_read(
        &json!({"path":SOURCE,"start_line":1,"end_line":2}),
        t.root()
    ));
    assert!(!revision.covers_read(&json!({"path":FILE}), t.root()));
    assert!(!revision.covers_read(&json!({"path":SOURCE,"start_line":50}), t.root()));
    let action = response(&t, &revert, 0.95);
    assert!(action.issue.is_none(), "{:?}", action.issue);
    let envelope = action.envelope.unwrap();
    assert_eq!(
        envelope.runtime_replaced_proposal.unwrap().suggested_args,
        revert
    );
    let action = &envelope.suggestions[0];
    assert_eq!(
        action.suggested_args,
        json!({"command":pending.command,"cwd":t.root()})
    );
    assert!(t
        .view()
        .unwrap()
        .matches_unittest_comparison(&action.suggested_args));
    assert!(action.reason.contains("sample=active") && action.reason.contains("new-failure"));
    assert_eq!(
        response(&t, &revert, 0.5).envelope.unwrap().suggestions[0].suggested_args,
        revert
    );
    let alternate = json!({"path":SOURCE,"search":NEW,"replace":"def total():\n    return 100\n"});
    assert_eq!(
        response(&t, &alternate, 0.95).envelope.unwrap().suggestions[0].suggested_args,
        alternate
    );

    super::source_repair::capture_operands(&mut t, "new-compare", "sample=absent", "4", "None");
    let revision = view(&t).unwrap();
    assert!(revision.post_edit_comparison.is_none());
    let receipts = json!(revision);
    assert_eq!(receipts["failure"]["measurement"]["input"], "sample=active");
    assert_eq!(receipts["later_measurement"]["input"], "sample=absent");
    assert_eq!(
        receipts["later_measurement"]["fields"]["total"],
        json!({"observed":4,"target":null})
    );
    let note = revision.handoff("patch_file", &revert, t.root()).unwrap();
    assert!(
        note.contains("sample=active")
            && note.contains("sample=absent measured total observed=4 expected=null")
    );
    assert!(
        agent::context_compaction::role_memory::input_probe::project(&t.messages, t.root())
            .is_none()
    );
}

#[test]
fn a_repeated_label_keeps_the_unchanged_difference_tied_to_both_receipts() {
    let mut t = trace(true);
    t.fail_with_clipping("new-failure", "0.02");
    t.read("new-read");
    capture_output(&mut t, "second-capture", "sample=active", 4);
    let revision = view(&t).unwrap();
    let note = revision
        .handoff("read_file", &json!({"path":SOURCE}), t.root())
        .unwrap();
    assert!(
        note.contains("prior-numbers")
            && note.contains("second-capture")
            && note.contains("same measured difference")
    );
    assert!(revision.post_edit_comparison.is_none());
}

#[test]
fn ambiguous_reads_missing_correlations_and_passed_checks_retire_the_advice() {
    let mut t = trace(true);
    let clean = t.messages.clone();
    let row = t
        .messages
        .iter_mut()
        .find(|r| r["tool_call_id"] == "old-source")
        .unwrap();
    row["content"] =
        json!("[src/value.py] (2 lines, 31 bytes) [range: lines 1-1; partial file]\ndef total():");
    assert!(view(&t).is_none());
    t.messages = clean.clone();
    let row = t
        .messages
        .iter_mut()
        .find(|r| r["tool_call_id"] == "try")
        .unwrap();
    let text = row["content"].as_str().unwrap().to_owned();
    row["content"] = json!(format!("{text}\n[hash] before=abc after=abc"));
    assert!(view(&t).is_none());
    t.messages = clean.clone();
    t.messages
        .push(json!({"role":"tool","tool_call_id":"orphan","content":"OK"}));
    assert!(view(&t).is_none());
    t.messages = clean.clone();
    t.append(
        "untracked",
        "exec",
        json!({"command":"python3 mutate.py"}),
        format!("OK (exit_code: 0)\ncwd: {}", t.path.display()),
    );
    assert!(view(&t).is_none());
    t.messages = clean.clone();
    t.append(
        "now-passes",
        "exec",
        json!({"command":CHECK}),
        format!("OK (exit_code: 0)\ncwd: {}", t.path.display()),
    );
    assert!(view(&t).is_none());
    t.messages = clean;
    assert!(agent::task_obligations::project_advisory(
        &t.messages,
        Some(CHECK),
        Some("/different")
    )
    .prior_failed_revision
    .is_none());
    t.messages
        .push(json!({"role":"user","content":"Start another task"}));
    assert!(view(&t).is_none());
}

#[test]
fn a_plain_task_can_recall_a_single_edited_file_without_a_contract() {
    let mut t = trace(false);
    t.messages[0]["content"] = json!("Fix the failing total.");
    assert_eq!(
        serde_json::to_value(view(&t).unwrap()).unwrap()["path"],
        SOURCE
    );
    t.append(
        "other",
        "write_file",
        json!({"path":"unrelated.py","content":"x"}),
        "OK: wrote 'unrelated.py' (1 lines, 1 bytes)".into(),
    );
    assert!(view(&t).is_none());
}
