use super::*;
use crate::tui::agent::{
    exec_verification::ExecVerificationContext, recovery_focus::RecoveryFocus, task_obligations,
    ToolCallData,
};
use serde_json::json;
use std::fs;

#[path = "fixture_rows_tests.rs"]
mod fixture_rows_tests;

const TEST: &str = "tests/format.rs";
const SOURCE: &str = "src/display.rs";
const CHECK: &str = "cargo test --locked --test format -q";
const TEST_BYTES: &str = r#"fn renders() {
    assert_eq!(output["health"]["ready"], false);
}
"#;
const CODE: &str = r#"fn display() {
    let response = json!({
        "health": {
            "is_ready": service.check(a, b),
            "notes": notes,
        },
    });
}
"#;
const PANIC: &str = "thread 'renders' (123) panicked at tests/format.rs:2:5:\nassertion `left == right` failed\n  left: Null\n right: false";

fn site() -> Site {
    Site {
        kind: "test_panic",
        line: 2,
        test_name: Some("renders".into()),
        current_source_line: Some(TEST_BYTES.lines().nth(1).unwrap().to_owned()),
        assertion: None,
    }
}

#[test]
fn operands_require_one_intact_matching_assertion_and_bounded_scalars() {
    let parse = |s: &str| {
        operands(&s.lines().collect::<Vec<_>>(), &site(), TEST, "/w")
            .map(|(l, r)| format!("{l}/{r}"))
    };
    assert_eq!(parse(PANIC).as_deref(), Some("Null/false"));
    assert_eq!(
        parse(&PANIC.replace("Null", "Number(3)").replace("false", "2")).as_deref(),
        Some("Number(3)/2")
    );
    for bad in [
        format!("{PANIC}\n{PANIC}"),
        PANIC.replace("renders", "someone_else"),
        PANIC.replace(TEST, "tests/somewhere.rs"),
        PANIC.replace(":2:5", ":7:5"),
        PANIC.replace("Null", "String(\"not a scalar\")"),
        PANIC.replace("false", "[1,2,3]"),
        PANIC.replace("right:", "actual:"),
        PANIC.replace("==", "!="),
        PANIC.replace("  left: Null\n", ""),
        PANIC.replace("false", &"1".repeat(26)),
    ] {
        assert!(parse(&bad).is_none(), "{bad}");
    }
}

fn record(
    messages: &mut Vec<Value>,
    focus: &mut RecoveryFocus,
    root: &str,
    id: &str,
    tool: &str,
    args: Value,
    output: String,
) {
    let call = ToolCallData {
        id: id.into(),
        name: tool.into(),
        arguments: args.to_string(),
        thought_signature: None,
    };
    let context = ExecVerificationContext::from_messages(Some(CHECK), messages);
    focus.record_result(&call, &output, Some(root), Some(CHECK), &context);
    messages.extend([
        json!({"role":"assistant","tool_calls":[call.to_json()]}),
        focus.tool_message(&call, output),
    ]);
}

#[test]
fn only_correlated_native_observations_can_compare_an_asserted_path_to_visible_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let ws = root.to_str().unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join(SOURCE), CODE).unwrap();
    let contract = json!({"version":1,"requirements":[{"id":"format","description":"Fix display.",
        "artifacts":[{"path":TEST,"kind":"test"},{"path":SOURCE,"kind":"source"}],"checks":[{"command":CHECK}]}]});
    let mut m = vec![
        json!({"role":"user","content":format!("Fix display.\n<task_requirements>\n{contract}\n</task_requirements>")}),
    ];
    let mut focus = RecoveryFocus::default();
    let (result, error) = crate::file_tools::tool_write_file(TEST, TEST_BYTES, Some(ws));
    assert!(!error);
    record(
        &mut m,
        &mut focus,
        ws,
        "write",
        "write_file",
        json!({"path":TEST,"content":TEST_BYTES}),
        result,
    );
    let fail = |messages: &mut Vec<Value>, focus: &mut RecoveryFocus, panic: &str| {
        record(
            messages,
            focus,
            ws,
            "check",
            "exec",
            json!({"command":CHECK,"cwd":ws}),
            format!("FAILED (exit_code: 101)\ncwd: {ws}\n{panic}"),
        )
    };
    // The digest quotes the panic header and equality line a second time.
    // Only the captured stream contains the two contiguous operands.
    let header = PANIC.lines().take(2).collect::<Vec<_>>().join("\n");
    let native = format!("[ERROR DIGEST — 2 line(s)]\n{header}\n\nstdout (tail):\nrunning 1 test\n\nstderr:\n{PANIC}");
    fail(&mut m, &mut focus, &native);
    let view = |messages: &[Value]| {
        json!(task_obligations::project_at(
            messages,
            Some(CHECK),
            Some(ws)
        ))
    };
    let assertion = |messages: &[Value]| {
        view(messages)["authored_test_failure"]["sites"][0]["assertion"].clone()
    };
    let pair = json!({"check_call_id":"check","left":"Null","right":"false"});
    assert_eq!(view(&m)["required_diagnostic_read"]["path"], TEST);
    assert_eq!(assertion(&m), pair);
    let read = |messages: &mut Vec<Value>, focus: &mut RecoveryFocus, id: &str, args: Value| {
        let (output, failed) = crate::file_tools::read_range::execute_args(&args, Some(ws));
        assert!(!failed);
        record(messages, focus, ws, id, "read_file", args, output);
    };
    read(&mut m, &mut focus, "diagnosis", json!({"path":TEST}));
    read(
        &mut m,
        &mut focus,
        "partial",
        json!({"path":SOURCE,"start_line":2,"end_line":5}),
    );
    assert_eq!(
        assertion(&m),
        pair,
        "partial object must not reveal other keys"
    );
    read(
        &mut m,
        &mut focus,
        "read",
        json!({"path":SOURCE,"start_line":2,"end_line":7}),
    );
    let restored: Vec<Value> = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    let diff = &assertion(&restored)["key_difference"];
    assert_eq!(
        diff,
        &json!({"asserted_path":["health","ready"],"visible_keys":["is_ready","notes"],"source":SOURCE,"line":3,"read_call_id":"read"})
    );
    let packet = json!({"task_obligations":view(&restored)});
    assert_eq!(
        packet["task_obligations"]["pending_exact_checks"],
        json!([CHECK])
    );
    let coder = task_obligations::prompt(&restored, Some(CHECK), Some(ws)).unwrap();
    let observer = crate::tui::events::observer_assist::build_tui_next_action_prompt(
        &packet,
        "en",
        "verification_failure",
    );
    for s in [coder, observer] {
        assert!(
            s.contains("is_ready") && s.contains("assertion.left") && s.contains("key_difference")
        );
    }
    let advisory = json!(task_obligations::project_advisory(
        &restored,
        Some(CHECK),
        Some(ws)
    ));
    assert!(advisory["authored_test_failure"]["sites"][0]
        .get("assertion")
        .is_none());
    fs::write(root.join(SOURCE), CODE.replace("is_ready", "is_valid")).unwrap();
    assert_eq!(
        assertion(&m),
        pair,
        "same-size outside edit invalidates the association"
    );
    fs::write(root.join(SOURCE), CODE).unwrap();
    fail(
        &mut m,
        &mut focus,
        &format!("stdout (tail):\n{PANIC}")
            .replace("Null", "Number(3)")
            .replace("false", "2"),
    );
    assert_eq!(
        assertion(&m),
        json!({"check_call_id":"check","left":"Number(3)","right":"2"})
    );
    for incomplete in [
        format!("[ERROR DIGEST — 4 line(s)]\n{PANIC}"),
        format!("stderr:\n{header}"),
        format!("stdout:\n{header}\n  left: Null\nstderr:\n right: false"),
        format!("stdout:\n{PANIC}\nstderr:\n{PANIC}"),
    ] {
        fail(&mut m, &mut focus, &incomplete);
        assert!(assertion(&m).is_null());
    }
}

#[test]
fn examples_ambiguous_or_present_keys_do_not_suggest_a_missing_field() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for code in [
        CODE.replace("is_ready", "ready"),
        CODE.replace("\"is_ready\"", "(dynamic)"),
        CODE.replace("is_ready", "notes"),
        CODE.replace("json!", "other!"),
        format!("const TEXT:&str = r#\"{CODE}\"#;"),
        format!("{CODE}\n{CODE}"),
        format!("/*{CODE}*/"),
    ] {
        fs::write(dir.path().join(SOURCE), code).unwrap();
        let mut s = site();
        s.assertion = Some(Comparison {
            check_call_id: "c".into(),
            left: "Null".into(),
            right: "false".into(),
            key_difference: None,
            input_omissions: None,
            repeated_input: None,
        });
        let (output, error) = crate::file_tools::tool_read_file(SOURCE, Some(root));
        assert!(!error);
        json_keys::attach(
            std::slice::from_mut(&mut s),
            root,
            "r",
            SOURCE,
            &json!({"path":SOURCE}),
            &output,
        );
        assert!(s.assertion.unwrap().key_difference.is_none(), "{output}");
    }
}

#[test]
fn parallel_failure_order_does_not_hide_the_middle_operand_or_grant_proof() {
    use crate::tui::agent::{build_failed_tool_output, inject_cwd};
    use std::collections::BTreeMap;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let root = path.to_str().unwrap();
    let contract = json!({"version":1,"requirements":[{"id":"format","description":"Fix display.",
        "artifacts":[{"path":TEST,"kind":"test"}],"checks":[{"command":CHECK}]}]});
    let text = format!("Fix display.\n<task_requirements>\n{contract}\n</task_requirements>");
    let mut history = vec![json!({"role":"user","content":text})];
    let contents = [
        TEST_BYTES.to_owned(),
        TEST_BYTES
            .replace("renders", "counts")
            .replace("false", "2"),
        TEST_BYTES.replace("renders", "another"),
    ]
    .concat();
    let (result, error) = crate::file_tools::tool_write_file(TEST, &contents, Some(root));
    assert!(!error);
    let mut focus = RecoveryFocus::default();
    record(
        &mut history,
        &mut focus,
        root,
        "write",
        "write_file",
        json!({"path":TEST,"content":contents}),
        result,
    );
    let runs = [
        PANIC.to_string(),
        PANIC
            .replace("renders", "counts")
            .replace(":2:5", ":5:5")
            .replace("Null", "Number(3)")
            .replace("false", "2"),
        PANIC
            .replace("renders", "another")
            .replace(":2:5", ":8:5")
            .replace("Null", "Bool(true)"),
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut m = history.clone();
        let mut f = focus.clone();
        let gap = "\nprogress\n".repeat(90);
        let stderr = order.map(|idx| runs[idx].as_str()).join(&gap);
        let output = inject_cwd(
            &build_failed_tool_output("running 3 tests", &stderr, 101),
            &format!("cwd: {root}"),
            None,
        );
        assert!(output.contains("output omitted"));
        record(
            &mut m,
            &mut f,
            root,
            "failure",
            "exec",
            json!({"command":CHECK}),
            output,
        );
        let mut result = m.pop().unwrap();
        f.retain_assertion_rows(&m, &mut result, root, "running 3 tests", &stderr);
        assert_eq!(result["rust_assertion_rows"].as_array().unwrap().len(), 3);
        m.push(result);
        assert!(crate::task_origin::provider_messages(&m)
            .last()
            .unwrap()
            .get("rust_assertion_rows")
            .is_none());
        let view = |messages: &[Value]| {
            json!(task_obligations::project_at(
                messages,
                Some(CHECK),
                Some(root)
            ))
        };
        let loaded: Vec<Value> = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        let work = view(&loaded);
        assert_eq!(work["pending_exact_checks"], json!([CHECK]));
        assert_eq!(work["required_diagnostic_read"]["path"], TEST);
        let observed: BTreeMap<_, _> = work["authored_test_failure"]["sites"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                assert_eq!(s["assertion"]["check_call_id"], "failure");
                (
                    s["line"].as_u64().unwrap(),
                    s["assertion"]["left"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            observed,
            BTreeMap::from([(2, "Null"), (5, "Number(3)"), (8, "Bool(true)")])
        );
        let rows = &mut m.last_mut().unwrap()["rust_assertion_rows"];
        rows[0]["name"] = json!("foreign");
        rows[1]["line"] = json!(999);
        rows[2]["left"] = json!("String(private)");
        assert!(view(&m)["authored_test_failure"]["sites"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s.get("assertion").is_none()));
    }
}
