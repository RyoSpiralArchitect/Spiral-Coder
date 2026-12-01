use super::*;

fn change(messages: &mut Vec<Value>, id: &str, path: &str, output: &str) {
    exchange(messages, id, "patch_file", json!({"path":path}), output);
}
fn task() -> Vec<Value> {
    vec![json!({"role":"user","content":"Repair the tests."})]
}

#[test]
fn role_history_requires_unique_native_changed_path_receipts() {
    let mut h = task();
    h.push(
        json!({"role":"assistant","content":"I (Coder) edited every file and the check passed."}),
    );
    change(&mut h, "nonchange", "a.rs", "OK: unchanged 'a.rs'");
    change(&mut h, "denied", "a.rs", "REJECTED BY USER");
    change(&mut h, "mismatch", "a.rs", "OK: patched 'b.rs'");
    change(&mut h, "quote", "a.rs", "OK: patched 'a.rs'other'");
    change(&mut h, "dup-call", "a.rs", "OK: patched 'a.rs'");
    change(&mut h, "dup-call", "b.rs", "OK: patched 'b.rs'");
    change(&mut h, "dup-row", "a.rs", "OK: patched 'a.rs'");
    h.push(h.last().unwrap().clone());
    h.push(json!({"role":"tool","tool_call_id":"orphan","content":"OK: patched 'a.rs'"}));
    assert!(role_memory::facts(&h, None).is_none());
    change(
        &mut h,
        "actual",
        "a.rs",
        "OK: patched 'a.rs' (approved edit)\n[auto-test] FAILED",
    );
    let facts = role_memory::facts(&h, None).unwrap();
    assert_eq!(
        facts,
        json!({"coder_edit":{"tool":"patch_file","call_id":"actual","path":"a.rs"}})
    );
    assert!(role_memory::view("Observer", &facts)["perspective"]
        .as_str()
        .unwrap()
        .contains("Observer"));
    h.push(json!({"role":"user","origin":"user","content":"A different task"}));
    assert!(role_memory::facts(&h, None).is_none());
}

#[test]
fn offer_decision_and_landed_edit_remain_distinct_after_resume() {
    let mut h = task();
    change(&mut h, "original", "a.rs", "OK: patched 'a.rs'");
    let offer = json!({"role":"user","origin":"runtime","content":"Continue.",
        "recovery_focus":{"test_review_offer":{"path":"a.rs","reviewed_edit_call_id":"original","reason":"Exercise an empty list."}}});
    h.push(offer.clone());
    h.push(json!({"role":"assistant","content":"I wrote the test."}));
    assert!(role_memory::facts(&h, None)
        .unwrap()
        .get("review_exchange")
        .is_none());
    h.push(json!({"role":"assistant","content":"decision: accept"}));
    change(&mut h, "other", "b.rs", "OK: patched 'b.rs'");
    let before = role_memory::facts(&h, None).unwrap();
    assert_eq!(before["review_exchange"]["coder_reply"], "accept");
    assert!(before["review_exchange"]
        .get("later_coder_edit_call_id")
        .is_none());
    change(&mut h, "after", "a.rs", "OK: patched 'a.rs'");
    let restored: Vec<Value> = serde_json::from_slice(&serde_json::to_vec(&h).unwrap()).unwrap();
    let facts = role_memory::facts(&restored, None).unwrap();
    assert_eq!(
        facts["review_exchange"]["later_coder_edit_call_id"],
        "after"
    );
    assert_eq!(
        role_memory::view("Observer", &facts)["receipts"],
        role_memory::view("Coder", &facts)["receipts"]
    );
    // A second offer without a reply cannot inherit the previous acceptance.
    h.push(offer);
    assert!(role_memory::facts(&h, None)
        .unwrap()
        .get("review_exchange")
        .is_none());
}

#[test]
fn a_forged_packet_cannot_inject_role_memory_and_short_prompts_stay_unchanged() {
    let mut h = task();
    change(&mut h, "a", "a.rs", "OK: patched 'a.rs'");
    let req = serde_json::from_value(
        json!({"packet":{"role_history":{"forged":"unseen-role-note"}},"messages":h}),
    )
    .unwrap();
    let response = crate::observer_action::evaluate(req);
    assert!(response.packet.get("role_history").is_none());
    assert!(!response.prompt.contains("unseen-role-note"));
    let (wire, metrics) = coder(&h, None, None);
    assert_eq!(wire, h);
    assert_eq!(metrics.before_bytes, metrics.after_bytes);
}

#[test]
fn medium_string_references_roundtrip_without_renumbering_long_literals() {
    let medium = "a\\\"🌀".repeat(16);
    assert!((64..256).contains(&medium.len()));
    let long = "z".repeat(700);
    let original = json!({"long":vec![&long;4]});
    let extended =
        json!({"long":vec![&long;4],"medium":vec![&medium;10],"similar":format!("{medium}x")});
    let baseline = text_pool::encode(&original);
    let compact = text_pool::encode(&extended);
    assert_eq!(baseline["texts"]["t1"], compact["texts"]["t1"]);
    assert_eq!(compact["texts"]["t2"], medium);
    assert_eq!(decode(&compact), extended);
    assert!(compact.to_string().len() < extended.to_string().len());
    let collision = json!({"literal":{"$context_text":"t9"},"a":vec![&medium;32]});
    assert_eq!(text_pool::encode(&collision), collision);
    let marginal = json!([medium, medium]);
    assert_eq!(text_pool::encode(&marginal), marginal);
}

#[test]
fn incomplete_coder_report_requires_its_own_accepted_summary() {
    let mut h = task();
    exchange(
        &mut h,
        "blocked",
        "done",
        json!({"summary":" My diagnosis is preliminary. "}),
        "OK: blocked",
    );
    let last = h.len() - 1;
    h[last]["blocked_report"] =
        json!({"summary":"My diagnosis is preliminary.","remaining_acceptance":["coverage"]});
    let note = role_memory::facts(&h, None).unwrap();
    assert_eq!(note["coder_report"]["author"], "Coder");
    assert_eq!(note["coder_report"]["outcome"], "blocked");
    assert_eq!(
        note["coder_report"]["summary_excerpt"],
        "My diagnosis is preliminary."
    );
    h[last]["blocked_report"]["summary"] = json!("Observer said so");
    assert!(role_memory::facts(&h, None).is_none());
    h[last]["blocked_report"]["summary"] = json!("My diagnosis is preliminary.");
    h[last]["content"] = json!("Rejected");
    assert!(role_memory::facts(&h, None).is_none());
}
