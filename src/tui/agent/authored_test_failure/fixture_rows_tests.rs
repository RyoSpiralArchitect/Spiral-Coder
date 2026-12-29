use super::*;
use crate::tui::agent::{build_failed_tool_output, inject_cwd};

const TASK: &str = "Count by tier. A missing tier means free. Keep paid accounts distinct.";
const INPUT: &str = r#"#[test]
fn renders() {
    load(&batch(json!([
        {"name":"one","tier":"free"},
        {"name":"paid"}
    ])));
    let rows = serde_json::json!([
        {"name":"three","tier":"free"},
        {"name":"four","tier":"paid"},
    ]);
    assert_eq!(output["free"], 2);
}
"#;

fn project(text: &str, task: &str, left: &str, right: &str) -> Value {
    let mut site = site();
    site.line = text.lines().position(|l| l.contains("assert_eq!")).unwrap() + 1;
    site.assertion = Some(Comparison {
        left: left.into(),
        right: right.into(),
        check_call_id: "failed".into(),
        key_difference: None,
        input_omissions: None,
        repeated_input: None,
    });
    let file = syn::parse_file(text).unwrap();
    json!(fixture_rows::project(&file, &site, task).and_then(|p| p.omissions))
}

fn expected() -> Value {
    json!({"field":"tier","explicit_at":{"free":[4,8],"paid":[9]},"absent_at":[5],
        "if_default":{"value":"free","explicit_plus_absent":"2 + 1 = 3","matches_operand":"left"}})
}

#[test]
fn quotes_only_named_inputs_from_the_matching_test_and_preserves_operand_order() {
    assert_eq!(project(INPUT, TASK, "Number(3)", "2"), expected());
    let reversed = INPUT.replace(r#"output["free"], 2"#, r#"2, output["free"]"#);
    let mut reversed_result = expected();
    reversed_result["if_default"]["matches_operand"] = json!("right");
    assert_eq!(project(&reversed, TASK, "2", "Number(3)"), reversed_result);
    for (left, right) in [
        ("2", "Number(3)"),
        ("Null", "2"),
        ("2", "2"),
        ("3", "1"),
        ("-1", "2"),
    ] {
        assert!(project(INPUT, TASK, left, right).is_null());
    }
    for task in [
        "Check tier paid",
        "Count tiers free paid",
        "Count free paid",
    ] {
        assert!(project(INPUT, task, "3", "2").is_null());
    }
}

#[test]
fn count_check_needs_a_unique_lookup_label_and_both_printed_counts() {
    let key = |k: &str| INPUT.replace(r#"output["free"]"#, &format!(r#"output["stats"]["{k}"]"#));
    assert_eq!(project(&key("free_accounts"), TASK, "3", "2"), expected());
    let mut rows_only = expected();
    rows_only.as_object_mut().unwrap().remove("if_default");
    for k in ["unfree", "free_paid", "accounts", "paid"] {
        assert_eq!(project(&key(k), TASK, "3", "2"), rows_only, "{k}");
    }
    assert_eq!(project(INPUT, TASK, "4", "2"), rows_only);
    let wrong_subtotal = INPUT.replace("], 2);", "], 3);");
    assert_eq!(project(&wrong_subtotal, TASK, "4", "3"), rows_only);
    let two_absent = INPUT.replace(
        r#"{"name":"paid"}"#,
        "{\"name\":\"paid\"},\n{\"name\":\"two\"}",
    );
    let check = project(&two_absent, TASK, "4", "2");
    assert_eq!(check["if_default"]["explicit_plus_absent"], "2 + 2 = 4");
    assert_eq!(check["absent_at"], json!([5, 6]));
}

#[test]
fn skips_ambiguous_rows_dynamic_fields_and_unrelated_setups() {
    let otherwise = r#"{"name":"paid"}"#;
    for bad in [
        r#"{"name":"paid","tier":null}"#,
        r#"{"name":"paid","tier":"free"}"#,
        r#"{"name":"paid","other":"free"}"#,
        r#"{"name":"paid","name":"three"}"#,
        r#"{"name":"paid",(key):"free"}"#,
        "helper()",
        "null",
    ] {
        assert!(
            project(&INPUT.replace(otherwise, bad), TASK, "3", "2").is_null(),
            "{bad}"
        );
    }
    for bad in [
        INPUT.replace(r#""tier":"paid""#, r#""tier":null"#),
        INPUT.replace(r#""tier":"paid""#, r#""tier":dynamic()"#),
        INPUT.replace(r#""tier":"paid""#, r#""tier":"private""#),
        INPUT.replace("renders", "someone_else"),
        INPUT.replace("#[test]", ""),
        INPUT
            .replace("load(&", "/* load(&")
            .replace("])));", "]))); */"),
        INPUT
            .replace("load(&", "if false {load(&")
            .replace("])));", "])));}"),
        INPUT
            .replace("load(&", "fn inner() {load(&")
            .replace("])));", "])));}"),
        INPUT.replace("load(&", "let f = || load(&"),
        INPUT.replace("load(&", "#[cfg(any())] load(&"),
        INPUT
            .replace("load(&", "let _ = \"ignored\"; other::load(&")
            .replace("batch(json!", "batch(other::json!"),
        INPUT.replace(",\n        {", ", {"),
        INPUT.replace(
            otherwise,
            &format!("{}{otherwise}", format!("{otherwise},\n").repeat(6)),
        ),
    ] {
        assert!(project(&bad, TASK, "3", "2").is_null(), "{bad}");
    }
}

#[test]
fn both_roles_receive_the_same_pre_read_hint_without_credit_or_stale_source() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let root = path.to_str().unwrap();
    let contract = json!({"version":1,"requirements":[{"id":"format","description":"Fix display.",
        "artifacts":[{"path":TEST,"kind":"test"}],"checks":[{"command":CHECK}]}]});
    let text = format!("{TASK}\n<task_requirements>\n{contract}\n</task_requirements>");
    let mut m = vec![crate::task_origin::user_message(
        text,
        crate::task_origin::MessageOrigin::User,
    )];
    let mut focus = RecoveryFocus::default();
    let (result, error) = crate::file_tools::tool_write_file(TEST, INPUT, Some(root));
    assert!(!error);
    record(
        &mut m,
        &mut focus,
        root,
        "write",
        "write_file",
        json!({"path":TEST,"content":INPUT}),
        result,
    );
    let stderr = PANIC
        .replace(":2:5", ":11:5")
        .replace("Null", "Number(3)")
        .replace("false", "2");
    let output = inject_cwd(
        &build_failed_tool_output("running 1 test", &stderr, 101),
        &format!("cwd: {root}"),
        None,
    );
    record(
        &mut m,
        &mut focus,
        root,
        "check",
        "exec",
        json!({"command":CHECK}),
        output,
    );
    let mut result = m.pop().unwrap();
    focus.retain_assertion_rows(&m, &mut result, root, "running 1 test", &stderr);
    m.push(result);
    let view = |m: &[Value]| json!(task_obligations::project_at(m, Some(CHECK), Some(root)));
    let work = view(&m);
    let key = "/authored_test_failure/sites/0/assertion/input_omissions";
    assert_eq!(work.pointer(key), Some(&expected()));
    assert_eq!(work["required_diagnostic_read"]["path"], TEST);
    assert_eq!(work["pending_exact_checks"], json!([CHECK]));
    let observer = crate::tui::events::observer_assist::build_tui_next_action_prompt(
        &json!({"task_obligations":work}),
        "en",
        "verification_failure",
    );
    assert!(observer.contains("start the primary reason with the omitted field"));
    let coder = task_obligations::prompt(&m, Some(CHECK), Some(root)).unwrap();
    for s in [observer, coder] {
        assert!(s.contains("Audit assertion.input_omissions") && s.contains(r#""absent_at":[5]"#));
        assert!(s.contains("2 + 1 = 3"));
        assert!(
            s.find("Audit assertion.input_omissions").unwrap()
                < s.find(r#""absent_at":[5]"#).unwrap()
        );
    }
    let advisory = json!(task_obligations::project_advisory(
        &m,
        Some(CHECK),
        Some(root)
    ));
    assert!(advisory.pointer(key).is_none());
    let mut unwritten = m.clone();
    unwritten.drain(1..3);
    assert!(view(&unwritten).pointer(key).is_none());
    let mut lost_revision = m.clone();
    lost_revision[1]["tool_calls"][0]["function"]["arguments"] =
        json!(json!({"path":TEST,"content":"truncated"}).to_string());
    assert!(view(&lost_revision).pointer(key).is_none());
    let mut restored: Vec<Value> =
        serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    assert_eq!(view(&restored).pointer(key), Some(&expected()));
    restored[0]["content"] = json!(format!(
        "Inspect.\n<task_requirements>\n{contract}\n</task_requirements>"
    ));
    restored.push(crate::task_origin::user_message(
        TASK,
        crate::task_origin::MessageOrigin::Runtime,
    ));
    assert!(view(&restored).pointer(key).is_none());
    fs::write(path.join(TEST), INPUT.replace("three", "other")).unwrap();
    assert!(view(&m).pointer(key).is_none());
    assert!(!task_obligations::prompt(&m, Some(CHECK), Some(root))
        .unwrap()
        .contains("Audit assertion.input_omissions"));
}
