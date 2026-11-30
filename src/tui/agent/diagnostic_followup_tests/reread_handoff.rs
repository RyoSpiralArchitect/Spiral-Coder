use super::source_repair::{fresh_output_trace, SOURCE};
use super::*;

fn advise(trace: &Trace, args: Value, confidence: f64) -> crate::observer_action::Response {
    crate::observer_action::evaluate(
        serde_json::from_value(json!({
            "packet":{"tool_root":trace.root(),"reread_handoff":{"read_call_id":"invented"}},
            "messages":trace.messages, "test_command":CHECK,
            "response":json!({"summary":"Inspect the calculation", "suggestions":[{
                "kind":"read","confidence":confidence,"suggested_tool":"read_file",
                "suggested_args":args}]}).to_string()
        }))
        .unwrap(),
    )
}

fn trace_and_read() -> (Trace, Value) {
    let mut trace = fresh_output_trace();
    let args = json!({"path":SOURCE,"start_line":4,"end_line":15});
    let file = "# header\n# inputs\nimport json\nif active:\n    total = left + right\nelse:\n    total = left\nemit(total)\n";
    std::fs::write(trace.path.join(SOURCE), file).unwrap();
    for id in ["first-source", "second-source"] {
        let (out, failed) = crate::file_tools::read_range::execute_args(&args, trace.root());
        assert!(!failed);
        trace.append(id, "read_file", args.clone(), out);
    }
    (trace, args)
}

#[test]
fn rejected_reread_carries_the_actual_source_case_and_recheck() {
    let (trace, args) = trace_and_read();
    let r = advise(&trace, args, 0.95);
    assert!(r.issue.is_some() && r.hint.is_none() && r.response_contract.is_none());
    assert!(r.packet.get("reread_handoff").is_none());
    let h = json!(r.reread_handoff.unwrap());
    assert_eq!(h["path"], SOURCE);
    assert_eq!(h["read_call_id"], "second-source");
    assert_eq!(
        h["comparison"],
        json!({"call_id":"cmp","fields":{"total":{"observed":4,"target":7}}})
    );
    assert_eq!(h["case"], "sample=active");
    assert_eq!(h["check"], CHECK);
    assert_eq!(h["source"][0]["start_line"], 4);
    assert_eq!(
        h["source"][0]["text"],
        "if active:\n    total = left + right\nelse:\n    total = left\nemit(total)\n"
    );
    let p = r.repair_prompt.unwrap();
    assert!(p.contains("[Measured source handoff]") && p.contains("total 4 -> 7 (+3)"));
}

#[test]
fn stale_uncertain_out_of_scope_and_ambiguous_reads_cannot_supply_an_edit_handoff() {
    let (mut trace, args) = trace_and_read();
    assert!(advise(&trace, args.clone(), 0.4).reread_handoff.is_none());
    let original = trace.messages.clone();
    let call = trace
        .messages
        .iter()
        .find(|m| m["tool_calls"][0]["id"] == "second-source")
        .unwrap()
        .clone();
    trace.messages.push(call);
    assert!(advise(&trace, args.clone(), 0.95).reread_handoff.is_none());
    trace.messages = original.clone();
    trace.messages[0]["content"] = json!(trace.messages[0]["content"]
        .as_str()
        .unwrap()
        .replace("\"kind\":\"source\"", "\"kind\":\"documentation\""));
    assert!(advise(&trace, args.clone(), 0.95).reread_handoff.is_none());
    trace.messages = original;
    trace.append(
        "edit",
        "patch_file",
        json!({"path":SOURCE}),
        format!("OK: patched '{SOURCE}'"),
    );
    assert!(advise(&trace, args.clone(), 0.95).reread_handoff.is_none());
    std::fs::write(trace.path.join(SOURCE), "total = changed\n").unwrap();
    assert!(advise(&trace, args, 0.95).reread_handoff.is_none());
}
