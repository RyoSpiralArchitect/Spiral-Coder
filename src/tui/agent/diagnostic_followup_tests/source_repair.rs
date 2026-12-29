use super::*;

pub(super) const SOURCE: &str = "src/value.py";

pub(super) fn add_source_contract(trace: &mut Trace, baseline_command: &str) {
    trace.messages[0]["content"] = json!(format!(
        "{TASK}\n<task_requirements>\n{}\n</task_requirements>",
        json!({
            "version": 1,
            "requirements": [{
                "id": "boundary",
                "description": "Keep the exact-limit control and reject the over-limit input.",
                "artifacts": [{"path": SOURCE, "kind": "source"}],
                "checks": [{"command": baseline_command, "baseline_failure": true}]
            }]
        })
    ));
    std::fs::create_dir_all(trace.path.join("src")).unwrap();
}

fn read_source(trace: &mut Trace, id: &str, args: Value) {
    let (output, failed) = read_range::execute_args(&args, trace.root());
    assert!(!failed, "{output}");
    trace.append(id, "read_file", args, output);
}

pub(super) fn fresh_output_trace() -> Trace {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    std::fs::write(
        trace.path.join(FILE),
        "self.assertEqual(expected(case), json.loads(result.stdout), context)\n",
    )
    .unwrap();
    trace.fail_with_clipping("failed", "0.01");
    trace.read("test-read");
    capture_output(&mut trace, "cmp", "sample=active", 4);
    trace
}

#[test]
fn declared_branch_requires_a_matching_native_read_and_current_comparison() {
    let mut t = fresh_output_trace();
    let path = "src/value.rs";
    t.messages[0]["content"] = json!(t.messages[0]["content"]
        .as_str()
        .unwrap()
        .replace(SOURCE, path));
    let code = "fn result(input: bool) {\n    let selected = input;\n    let total = if selected { 4 } else { 7 };\n}\n";
    std::fs::write(t.path.join(path), code).unwrap();
    let packet = |t: &Trace| {
        let mut packet = json!({"tool_root":t.root()});
        agent::context_compaction::role_memory::attach_observer(&mut packet, &t.messages);
        packet
            .pointer("/role_history/receipts/source_branch")
            .cloned()
    };
    assert!(packet(&t).is_none());
    read_source(&mut t, "branch-read", json!({"path":path}));
    let branch = packet(&t).unwrap();
    assert_eq!(branch["input"], "sample=active");
    assert_eq!(branch["read_call_id"], "branch-read");
    assert_eq!(branch["comparison_call_id"], "cmp");
    assert_eq!(
        branch["guard"]["definition"],
        json!({"line":2,"text":"let selected = input;"})
    );
    assert_eq!(
        branch["guard"]["assignments"][0],
        json!({"field":"total","when_true":{"line":3,"text":"{ 4 }"},"when_false":{"line":3,"text":"{ 7 }"}})
    );
    // A packet can project the recorded source on another machine without opening its root.
    std::fs::remove_file(t.path.join(path)).unwrap();
    assert_eq!(packet(&t).as_ref(), Some(&branch));

    let clean = t.messages.clone();
    for id in ["orphan-edit", "branch-read"] {
        t.messages
            .push(json!({"role":"tool","tool_call_id":id,"content":"OK: patched 'src/value.rs'"}));
        assert!(packet(&t).is_none(), "ambiguous edit after the read: {id}");
        std::fs::write(
            t.path.join(path),
            code.replace("let selected = input", "let selected = !input"),
        )
        .unwrap();
        read_source(&mut t, "fresh-branch", json!({"path":path}));
        assert!(
            packet(&t).is_none(),
            "a later read cannot refresh older operands: {id}"
        );
        t.messages.clone_from(&clean);
    }

    t.fail_with_clipping("next-failure", "0.04");
    assert!(packet(&t).is_none());
}

pub(super) fn capture_output(trace: &mut Trace, id: &str, label: &str, actual: i64) {
    capture_operands(trace, id, label, &actual.to_string(), "7");
}

pub(super) fn capture_operands(
    trace: &mut Trace,
    id: &str,
    label: &str,
    actual: &str,
    target: &str,
) {
    let followup = trace.view().unwrap();
    let args = json!(followup)["unittest_comparison"]["arguments"].clone();
    let root = trace.path.to_str().unwrap().to_owned();
    let output = format!("Focused unittest: test_failure.Check.test_value tests: 1\nAssertion input label: {label}\nAssertion difference (- first operand, + second operand):\n-   'total': {target},\n+   'total': {actual},\n[end focused unittest comparison]");
    let receipt = followup
        .observed_comparison(args["command"].as_str().unwrap(), &root, &output)
        .unwrap();
    let body = agent::inject_cwd(
        &agent::build_failed_tool_output(&output, "", 1),
        &format!("cwd: {root}"),
        None,
    );
    trace.append(id, "exec", args, body);
    let row = trace.messages.pop().unwrap();
    trace.messages.push(receipt.attach(row));
}

#[test]
fn a_fresh_comparison_checks_the_observer_edit_before_handoff() {
    let mut trace = fresh_output_trace();
    let root = trace.path.to_str().unwrap().to_owned();
    let evaluate = |trace: &Trace, suggestion: &Value| {
        crate::observer_action::evaluate(serde_json::from_value(json!({
            "packet":{"tool_root":root},"messages":trace.messages,"test_command":CHECK,
            "response":json!({"suggestions":[suggestion],"response_contract":{"required":true}}).to_string()
        })).unwrap())
    };
    let mut edit = json!({"kind":"edit","confidence":0.9,"reason":"Update public total.",
        "suggested_tool":"patch_file","suggested_args":{"path":SOURCE,"search":"base","replace":"base + active"}});
    let missing = evaluate(&trace, &edit);
    assert!(missing.issue.as_deref().unwrap().contains("total 4 -> 7"));
    assert!(missing.hint.is_none() && missing.response_contract.is_none());
    edit["output_effect"] =
        json!({"comparison_call_id":"cmp","field":"total","observed":4,"predicted":7});
    let accepted = evaluate(&trace, &edit);
    assert!(accepted.issue.is_none());
    assert!(accepted.hint.unwrap().contains("total 4 -> 7"));
    // A subsequent failed rerun could identify a different input even without an edit.
    trace.fail("next-failure", 8, "0.02");
    let stale = evaluate(&trace, &edit);
    assert!(stale
        .packet
        .pointer("/role_history/receipts/tool_observation/output_comparison")
        .is_none());
    assert!(stale.hint.is_none());
}

#[test]
fn baseline_source_read_yields_once_with_the_test_and_current_source() {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    let text = "def validate(value):\n    return value\n";
    std::fs::write(trace.path.join(SOURCE), text).unwrap();
    trace.fail("failed", 2, "0.01");
    read_source(&mut trace, "too-early", json!({"path":SOURCE}));
    trace.read("test");
    assert!(trace.view().is_none());
    read_source(&mut trace, "source", json!({"path":SOURCE}));

    let followup = trace.view().unwrap();
    assert!(followup.should_yield());
    let view = serde_json::to_value(&followup).unwrap();
    assert_eq!(view["latest_failure_call_id"], "failed");
    assert_eq!(view["diagnostic_read_call_id"], "test");
    let source = &view["source_repair"];
    assert_eq!(source["path"], SOURCE);
    assert_eq!(source["read_call_id"], "source");
    assert!(source["test_read"]
        .as_str()
        .unwrap()
        .ends_with("assert actual == expected\n"));
    assert!(source["implementation_read"]
        .as_str()
        .unwrap()
        .ends_with(text));

    let packet = json!({"task_obligations":{"diagnostic_followup":view}});
    let observer = crate::observer_action::intervention::prompt(&packet);
    assert!(observer.contains("Quote the invariant to preserve in the primary reason"));
    assert!(observer.contains("propose one exact patch_file"));
    assert!(observer.contains("def validate(value)"));
    let coder =
        agent::task_obligations::prompt(&trace.messages, Some(CHECK), trace.root()).unwrap();
    assert!(coder.contains("Use known evidence for validation"));
    assert!(coder.contains("read_call_id"));
    assert!(
        !coder.contains("def validate(value)"),
        "the Coder already receives the native read"
    );

    read_source(&mut trace, "repeated", json!({"path":SOURCE}));
    assert!(!trace.view().unwrap().should_yield());
    trace.fail("same", 2, "0.12");
    trace.read("test-again");
    read_source(&mut trace, "read-again", json!({"path":SOURCE}));
    assert!(!trace.view().is_some_and(|followup| followup.should_yield()));
}

#[test]
fn only_a_complete_declared_source_read_can_supply_the_pre_edit_return() {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    std::fs::write(
        trace.path.join(SOURCE),
        "line of implementation\n".repeat(600),
    )
    .unwrap();
    std::fs::write(trace.path.join("src/notes.py"), "# unrelated\n").unwrap();
    trace.fail("failed", 2, "0.01");
    trace.read("test");
    read_source(&mut trace, "unrelated", json!({"path":"src/notes.py"}));
    read_source(&mut trace, "prefix", json!({"path":SOURCE}));
    assert!(trace.view().is_none());

    read_source(
        &mut trace,
        "range",
        json!({"path":SOURCE,"start_line":450,"end_line":460}),
    );
    let view = trace.view().unwrap();
    assert!(view.should_yield());
    assert!(
        serde_json::to_value(view).unwrap()["source_repair"]["implementation_read"]
            .as_str()
            .unwrap()
            .contains("range: lines 450-460")
    );

    trace.append(
        "potential-write",
        "exec",
        json!({"command":"python3 side_effect.py"}),
        format!("FAILED (exit_code: 1)\ncwd: {}", trace.path.display()),
    );
    assert!(
        trace.view().is_none(),
        "an executed process can stale both reads"
    );
}

#[test]
fn other_baseline_ownership_and_a_prior_edit_cannot_start_a_source_return() {
    for prior_edit in [false, true] {
        let mut trace = Trace::new();
        let declared_check = if prior_edit {
            CHECK
        } else {
            "python3 other.py"
        };
        add_source_contract(&mut trace, declared_check);
        std::fs::write(trace.path.join(SOURCE), "value = None\n").unwrap();
        if prior_edit {
            trace.append(
                "edit",
                "patch_file",
                json!({"path":SOURCE}),
                format!("OK: patched '{SOURCE}'"),
            );
        }
        trace.fail("failed", 2, "0.01");
        trace.read("test");
        read_source(&mut trace, "source", json!({"path":SOURCE}));
        assert!(trace.view().is_none());
    }
}

// The transcript marker is written by native file dispatch only after the
// exact accepted Observer action succeeds.
fn accepted_source_read(trace: &mut Trace, id: &str, start: usize, end: usize) {
    read_source(
        trace,
        id,
        json!({"path":SOURCE,"start_line":start,"end_line":end}),
    );
    trace.messages.last_mut().unwrap()[METADATA_KEY]["accepted_observer_read"] = json!(true);
}

#[test]
fn accepted_additional_read_returns_only_for_previously_unseen_lines() {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    let text = (1..=50)
        .map(|n| format!("value_{n} = {n}\n"))
        .collect::<String>();
    std::fs::write(trace.path.join(SOURCE), text).unwrap();
    trace.fail("failed", 2, "0.01");
    trace.read("test");
    read_source(
        &mut trace,
        "first",
        json!({"path":SOURCE,"start_line":1,"end_line":10}),
    );
    assert!(trace.view().unwrap().should_yield());
    accepted_source_read(&mut trace, "contained", 4, 10);
    assert!(!trace.view().unwrap().should_yield());

    // Reading new lines on Coder's own initiative is useful, but it is not
    // execution of the Observer's additional read.
    read_source(
        &mut trace,
        "independent",
        json!({"path":SOURCE,"start_line":11,"end_line":20}),
    );
    assert!(!trace.view().unwrap().should_yield());
    accepted_source_read(&mut trace, "already-covered", 8, 18);
    assert!(!trace.view().unwrap().should_yield());
    accepted_source_read(&mut trace, "additional", 19, 25);

    let updated = trace.view().unwrap();
    assert!(updated.should_yield());
    assert!(updated.is_additional_source_return());
    let view = serde_json::to_value(updated).unwrap();
    let repair = &view["source_repair"];
    assert_eq!(repair["previous_read_call_id"], "first");
    assert_eq!(repair["read_call_id"], "additional");
    assert_eq!(view["diagnostic_read_call_id"], "test");
    assert!(repair["implementation_read"]
        .as_str()
        .unwrap()
        .contains("value_25 = 25"));
    assert!(crate::observer_action::intervention::prompt(
        &json!({"task_obligations":{"diagnostic_followup":view}})
    )
    .contains("The additional read you requested has returned with new lines"));

    accepted_source_read(&mut trace, "third-window", 26, 35);
    let retained = trace.view().unwrap();
    assert!(!retained.should_yield());
    assert_eq!(
        serde_json::to_value(retained).unwrap()["source_repair"]["read_call_id"],
        "additional"
    );
}

#[tokio::test]
async fn additional_source_return_preserves_the_delivery_allowance() {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    std::fs::write(trace.path.join(SOURCE), "value = 1\nlimit = 2\n").unwrap();
    trace.fail("failed", 2, "0.01");
    trace.read("test");
    read_source(
        &mut trace,
        "first",
        json!({"path":SOURCE,"start_line":1,"end_line":1}),
    );
    accepted_source_read(&mut trace, "additional", 2, 2);

    for (remaining, expected) in [(3, false), (4, true)] {
        let budget = crate::work_budget::WorkBudget::new(trace.root().unwrap(), remaining, None)
            .with_observer_return(1);
        let ready = crate::work_budget::scope(
            Some(crate::work_budget::Context {
                budget,
                role: "coder",
            }),
            async {
                agent::observer_handoff::after_diagnostic_read(
                    &trace.focus,
                    &trace.messages,
                    trace.root(),
                    Some(CHECK),
                    3,
                    4,
                )
                .is_some()
            },
        )
        .await;
        assert_eq!(ready, expected, "remaining task requests: {remaining}");
    }
}

#[test]
fn grounded_rust_comparison_uses_the_observed_binding() {
    const RUST: &str = "src/value.rs";
    let search = "    if output.map_or(false, |n| n > limit)\n    {\n        return false;\n    }";
    let source = format!("fn within_limit(output: Option<u32>, limit: u32) -> bool {{\n    let wire_total = 3;\n{search}\n    true\n}}\n");
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    trace.messages[0]["content"] = json!(trace.messages[0]["content"]
        .as_str()
        .unwrap()
        .replace(SOURCE, RUST));
    std::fs::write(trace.path.join(RUST), source).unwrap();
    trace.fail("failed", 2, "0.01");
    trace.read("test");
    read_source(
        &mut trace,
        "known",
        json!({"path":RUST,"start_line":1,"end_line":2}),
    );
    read_source(
        &mut trace,
        "guard",
        json!({"path":RUST,"start_line":3,"end_line":9}),
    );
    let resolution = |name: &str| {
        let replacement = search.replace("    {", &format!("        || {name} > limit\n    {{"));
        let raw = json!({
            "summary":"Keep unknown output and validate the known total",
            "suggestions":[{"kind":"edit","reason":"Add a strict guard","confidence":0.96,
                "suggested_tool":"patch_file","suggested_args":{"path":RUST,"search":search,"replace":replacement}}]
        }).to_string();
        crate::observer_action::resolve_advice(
            &raw,
            &trace.messages,
            Some(CHECK),
            trace.root(),
            Some(12),
        )
    };
    let wrong = resolution("finalized_wire_total");
    assert!(wrong
        .issue
        .as_deref()
        .unwrap()
        .contains("`finalized_wire_total`"));
    assert!(
        resolution("total").issue.is_some(),
        "substring hits cannot prove an identifier"
    );
    let correct = resolution("wire_total");
    assert!(correct.issue.is_none());
    assert_eq!(
        crate::tui::suggestion::primary_suggestion(correct.envelope.as_ref().unwrap())
            .unwrap()
            .suggested_tool
            .as_deref(),
        Some("patch_file")
    );
}

#[test]
fn only_an_unseen_declared_source_range_qualifies_for_selection_repair() {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    std::fs::write(
        trace.path.join(SOURCE),
        "value = 1\nlimit = 2\nreturn True\n",
    )
    .unwrap();
    trace.fail("failed", 2, "0.01");
    trace.read("test");
    read_source(
        &mut trace,
        "first",
        json!({"path":SOURCE,"start_line":1,"end_line":1}),
    );
    let followup = trace.view().unwrap();
    let root = trace.root().unwrap();
    for (path, start, end, expected) in [
        (SOURCE, 2, 3, true),
        (SOURCE, 1, 1, false),
        (SOURCE, 8, 9, false),
        (SOURCE, 1, 400, false),
        ("src/other.py", 2, 3, false),
    ] {
        let read = read_range::ReadRequest {
            path: path.into(),
            start_line: Some(start),
            end_line: Some(end),
        };
        assert_eq!(followup.accepts_source_range(&read, root), expected);
    }
    accepted_source_read(&mut trace, "second", 2, 2);
    let after = trace.view().unwrap();
    assert!(!after.accepts_source_range(
        &read_range::ReadRequest {
            path: SOURCE.into(),
            start_line: Some(3),
            end_line: Some(3)
        },
        trace.root().unwrap()
    ));
}

#[test]
fn previously_returned_prefix_supplies_the_observers_missing_range() {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    let lines: Vec<String> = (1..=400)
        .map(|n| format!("value_{n:03} = 'source line {n:03}'\r\n"))
        .collect();
    std::fs::write(trace.path.join(SOURCE), lines.concat()).unwrap();
    trace.fail("failed", 2, "0.01");
    trace.read("test");
    read_source(&mut trace, "prefix", json!({"path":SOURCE}));
    assert!(trace.view().is_none());
    read_source(
        &mut trace,
        "range",
        json!({"path":SOURCE,"start_line":190,"end_line":320}),
    );
    let view = serde_json::to_value(trace.view().unwrap()).unwrap();
    let excerpt = &view["source_repair"]["preceding_lines"];
    let first = excerpt["start_line"]
        .as_u64()
        .expect("complete preceding lines") as usize;
    assert!((70..=100).contains(&first));
    assert_eq!(excerpt["read_call_id"], "prefix");
    assert_eq!(excerpt["end_line"], 189);
    assert_eq!(excerpt["text"], lines[first - 1..189].concat());
    let request = |start, end| {
        json!({"summary":"Check the missing branch","suggestions":[
        {"kind":"read","reason":"Inspect the preceding branch","confidence":0.95,
         "suggested_tool":"read_file","suggested_args":{"path":SOURCE,"start_line":start,"end_line":end}}]}).to_string()
    };
    let issue = |start, end| {
        crate::observer_action::resolve_advice(
            &request(start, end),
            &trace.messages,
            Some(CHECK),
            trace.root(),
            Some(12),
        )
        .issue
    };
    assert!(issue(100, 210).unwrap().contains("already quoted"));
    assert!(issue(300, 350).is_none(), "an unseen line stays available");
    assert!(
        issue(1, 30).is_none(),
        "lines outside the delivered excerpt stay available"
    );
    let coder =
        agent::task_obligations::prompt(&trace.messages, Some(CHECK), trace.root()).unwrap();
    assert!(
        !coder.contains(&lines[105]),
        "no duplicate source bytes in Coder obligations"
    );
}

#[test]
fn accepted_continuation_keeps_the_prefix_attached_to_the_first_window_only() {
    let lines: Vec<String> = (1..=540)
        .map(|n| format!("value_{n:03} = 'source line {n:03}'\r\n"))
        .collect();
    for (start, changed, keep) in [(380, false, true), (381, false, false), (380, true, false)] {
        let mut trace = Trace::new();
        add_source_contract(&mut trace, CHECK);
        std::fs::write(trace.path.join(SOURCE), lines.concat()).unwrap();
        trace.fail("failed", 2, "0.01");
        trace.read("test");
        read_source(&mut trace, "prefix", json!({"path":SOURCE}));
        read_source(
            &mut trace,
            "first",
            json!({"path":SOURCE,"start_line":180,"end_line":379}),
        );
        let initial = json!(trace.view().unwrap())["source_repair"]["preceding_lines"].clone();
        assert_eq!(initial["end_line"], 179);
        if changed {
            std::fs::write(
                trace.path.join(SOURCE),
                format!("{}extra = 1\n", lines.concat()),
            )
            .unwrap();
        }
        accepted_source_read(&mut trace, "next", start, 532);
        let followup = trace.view().unwrap();
        let view = json!(followup);
        let source = &view["source_repair"];
        assert_eq!(source["previous_read_call_id"], "first");
        assert_eq!(source["read_call_id"], "next");
        if !keep {
            assert!(source["preceding_lines"].is_null());
            continue;
        }
        assert_eq!(source["preceding_lines"], initial);
        let issue = |first| {
            followup.covered_source_read(
                &json!({"path":SOURCE,"start_line":first,"end_line":203}),
                trace.root().unwrap(),
            )
        };
        let covered = issue(130).unwrap();
        assert!(covered.contains("previous_implementation_read") && covered.contains("first"));
        assert!(issue(10).is_none());
        let coder =
            agent::task_obligations::prompt(&trace.messages, Some(CHECK), trace.root()).unwrap();
        assert!(
            !coder.contains("value_145 ="),
            "Coder already has the source text"
        );
        let prompt = crate::observer_action::intervention::prompt(
            &json!({"task_obligations":{"diagnostic_followup":view}}),
        );
        assert!(prompt.contains("previous_implementation_read"));
    }
}

#[test]
fn edited_overlap_cannot_join_the_clipped_prefix_to_a_later_read() {
    let mut trace = Trace::new();
    add_source_contract(&mut trace, CHECK);
    let source = (1..=400)
        .map(|n| format!("value_{n:03} = 'source line {n:03}'\n"))
        .collect::<String>();
    std::fs::write(trace.path.join(SOURCE), &source).unwrap();
    trace.fail("failed", 2, "0.01");
    trace.read("test");
    read_source(&mut trace, "prefix", json!({"path":SOURCE}));
    std::fs::write(
        trace.path.join(SOURCE),
        source.replace("source line 200", "change line 200"),
    )
    .unwrap();
    read_source(
        &mut trace,
        "range",
        json!({"path":SOURCE,"start_line":190,"end_line":320}),
    );
    assert!(
        serde_json::to_value(trace.view().unwrap()).unwrap()["source_repair"]["preceding_lines"]
            .is_null()
    );
}
