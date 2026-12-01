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
    let request = t.messages[0]["content"].as_str().unwrap();
    let (text, block) = request.split_once("<task_requirements>").unwrap();
    let mut contract: Value =
        serde_json::from_str(block.trim_end_matches("</task_requirements>").trim()).unwrap();
    contract["requirements"][0]["artifacts"]
        .as_array_mut()
        .unwrap()
        .extend([
            json!({"path":"guide.md","kind":"documentation"}),
            json!({"path":"contract.md","kind":"spec"}),
        ]);
    t.messages[0]["content"] = json!(format!(
        "{text}<task_requirements>\n{contract}\n</task_requirements>"
    ));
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
        if path.ends_with(".md") {
            t.append(
                "second-change",
                "write_file",
                json!({"path":path,"content":"guide"}),
                format!("OK: wrote '{path}' (1 lines, 5 bytes)"),
            );
        } else {
            t.append(
                "second-change",
                "patch_file",
                json!({"path":path,"search":"b","replace":"c"}),
                format!("OK: patched '{path}'"),
            );
        }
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

#[test]
fn declared_guide_write_keeps_the_measured_experiment_and_its_exact_check_pending() {
    let t = fixture_probe_trace(Some("guide.md"));
    let r = advise(&t, t.root(), 0.95);
    let probe = &r.packet["task_obligations"]["input_probe"];
    assert_eq!(probe["source_edit_count"], 1);
    assert_eq!(probe["documentation_edit_count"], 1);
    assert_eq!(probe["previous_comparison_call_id"], "cmp");
    assert_eq!(probe["comparison_call_id"], "after");
    assert!(r.packet.pointer(PATH).is_none());
    let obligations = agent::task_obligations::project_advisory(&t.messages, Some(CHECK), t.root());
    assert!(obligations.pending_exact_checks.contains(&CHECK.to_owned()));
    assert_eq!(
        r.envelope.unwrap().suggestions[0].suggested_tool.as_deref(),
        Some("exec")
    );
}

#[test]
fn other_artifacts_and_document_writes_after_the_recheck_do_not_offer_the_probe() {
    for file in ["undeclared.md", "contract.md"] {
        let t = fixture_probe_trace(Some(file));
        assert!(advise(&t, t.root(), 0.95)
            .packet
            .pointer("/task_obligations/input_probe")
            .is_none());
    }
    let mut t = fixture_probe_trace(Some("guide.md"));
    let doc = t
        .messages
        .iter()
        .position(|r| r["tool_call_id"] == "second-change")
        .unwrap();
    let exchange = t.messages.drain(doc - 1..=doc).collect::<Vec<_>>();
    let after_check = t
        .messages
        .iter()
        .position(|r| r["tool_call_id"] == "recheck")
        .unwrap()
        + 1;
    t.messages.splice(after_check..after_check, exchange);
    assert!(advise(&t, t.root(), 0.95)
        .packet
        .pointer("/task_obligations/input_probe")
        .is_none());
}

#[test]
fn only_a_matching_native_fixture_result_enters_role_history() {
    use agent::context_compaction::role_memory::{fixture_measurement, input_probe};
    let mut t = fixture_probe_trace(Some("guide.md"));
    let root = t.path.to_str().unwrap().to_owned();
    let probe = input_probe::project(&t.messages, Some(&root)).unwrap();
    let call = ToolCallData {
        id: "actual-probe".into(),
        name: "exec".into(),
        arguments: json!({"check_id":probe.check.id,"command":probe.check.command,"cwd":root})
            .to_string(),
        thought_signature: None,
    };
    let data = json!({"control":{"total":4},"variant":{"total":4},"file":"active.json","array":"rows","records_before":2,
        "records_after":1,"removed_index":1,"other_changed_integers":[{"pointer":"/pending/count","control":2,"variant":1}],"additional_changes_clipped":false});
    let stdout = format!("Fixture input probe: {data}");
    assert!(
        fixture_measurement::capture(&t.messages, &call, Some(&root), &root, &stdout).is_some()
    );
    let mut bad = data.clone();
    bad["control"]["total"] = json!(7);
    assert!(fixture_measurement::capture(
        &t.messages,
        &call,
        Some(&root),
        &root,
        &format!("Fixture input probe: {bad}")
    )
    .is_none());
    assert!(
        fixture_measurement::capture(&t.messages, &call, Some(&root), "/other", &stdout).is_none()
    );
    let mut unrelated = call.clone();
    unrelated.arguments =
        json!({"command":format!("{} extra",probe.check.command),"cwd":root}).to_string();
    assert!(
        fixture_measurement::capture(&t.messages, &unrelated, Some(&root), &root, &stdout)
            .is_none()
    );
    let output = agent::inject_cwd(
        &agent::build_ok_tool_output(&stdout),
        &format!("cwd: {root}"),
        None,
    );
    t.messages
        .push(json!({"role":"assistant","tool_calls":[call.to_json()]}));
    t.messages.push(t.focus.tool_message(&call, output));
    let field = "/role_history/receipts/fixture_measurement";
    let response = advise(&t, t.root(), 0.9);
    let actual = response.packet.pointer(field).unwrap();
    assert_eq!(actual["comparison_call_id"], "after");
    assert_eq!(actual["call_id"], "actual-probe");
    assert_eq!(actual["control"], data["control"]);
    assert_eq!(
        actual["other_changed_integers"],
        data["other_changed_integers"]
    );
    assert_eq!(actual["predates_later_work"], false);
    let before_edit = t.messages.clone();
    for _ in 0..2 {
        t.append(
            "reused",
            "patch_file",
            json!({"path":SOURCE}),
            format!("OK: patched '{SOURCE}'"),
        );
    }
    assert_eq!(
        advise(&t, t.root(), 0.9).packet.pointer(field).unwrap()["predates_later_work"],
        true
    );
    t.messages = before_edit;
    t.messages.push(
        json!({"role":"tool","tool_call_id":"orphan","content":"OK: patched 'src/value.py'"}),
    );
    assert_eq!(
        advise(&t, t.root(), 0.9).packet.pointer(field).unwrap()["predates_later_work"],
        true
    );
}

#[test]
fn long_fixture_measurement_survives_session_reload_and_role_compaction() {
    use crate::agent_session::AgentSession;
    use agent::context_compaction::role_memory::{fixture_measurement, input_probe};
    let mut t = fixture_probe_trace(None);
    let root = t.path.to_str().unwrap().to_owned();
    // The current task has enough earlier, superseded edits to trigger normal Coder compaction.
    let mut earlier = Vec::new();
    for i in 0..25 {
        let id = format!("old-{i}");
        earlier.push(json!({"role":"assistant","tool_calls":[{"id":id,"type":"function",
            "function":{"name":"write_file","arguments":json!({"path":"old.txt","content":"old line\n".repeat(600)}).to_string()}}]}));
        earlier.push(json!({"role":"tool","tool_call_id":id,"content":"OK: wrote 'old.txt'"}));
    }
    t.messages.splice(1..1, earlier);
    let probe = input_probe::project(&t.messages, Some(&root)).unwrap();
    let call = ToolCallData {
        id: "long-probe".into(),
        name: "exec".into(),
        thought_signature: None,
        arguments: json!({"command":probe.check.command,"check_id":probe.check.id,"cwd":root})
            .to_string(),
    };
    let changes: Vec<_> = (0..8).map(|i| json!({"pointer":format!("/field_{i}/{}", "x".repeat(160)), "control":2, "variant":1})).collect();
    let data = json!({"control":{"total":4},"variant":{"total":4},"file":"active.json","array":"rows",
        "records_before":2,"records_after":1,"removed_index":1,"other_changed_integers":changes,"additional_changes_clipped":false});
    let stdout = format!("Fixture input probe: {data}");
    let receipt =
        fixture_measurement::capture(&t.messages, &call, Some(&root), &root, &stdout).unwrap();
    let output = agent::inject_cwd(
        &agent::build_ok_tool_output(&stdout),
        &format!("cwd: {root}"),
        None,
    );
    let display = agent::compact_success_tool_result_for_history("exec", &output);
    assert!(!display.contains(&stdout));
    let mut row = t.focus.tool_message(&call, display);
    receipt.attach(&mut row);
    assert!(crate::task_origin::provider_messages(&[row.clone()])[0]
        .get("recovery_focus")
        .is_none());
    t.messages.extend([
        json!({"role":"assistant","tool_calls":[call.to_json()]}),
        row,
    ]);
    let saved = t.path.join("session.json");
    AgentSession::save_atomic(
        &saved,
        &AgentSession::new(Some(root.clone()), None, None, None, t.messages.clone()),
    )
    .unwrap();
    t.messages = AgentSession::load(&saved).unwrap().messages;
    let field = "/role_history/receipts/fixture_measurement";
    let packet = advise(&t, Some(&root), 0.9).packet;
    let measured = packet.pointer(field).unwrap();
    assert_eq!(
        measured["other_changed_integers"],
        data["other_changed_integers"]
    );
    assert_eq!(measured["predates_later_work"], false);
    let (wire, metrics) = agent::context_compaction::coder(&t.messages, Some(CHECK), Some(&root));
    assert!(metrics.compacted_exchanges > 0);
    let coder: Value = wire
        .iter()
        .find_map(|m| {
            serde_json::from_str(
                m["content"]
                    .as_str()?
                    .strip_prefix("[Historical context projection]\n")?,
            )
            .ok()
        })
        .unwrap();
    let coder = coder.get("value").unwrap_or(&coder).pointer(field).unwrap();
    assert_eq!(
        coder["other_changed_integers"],
        measured["other_changed_integers"]
    );
    assert_eq!(coder["control"], measured["control"]);
    assert!(advise(&t, Some("/another-root"), 0.9)
        .packet
        .pointer(field)
        .is_none());
    // Stored data has the same command/control binding checks as legacy stdout.
    let index = t.messages.len() - 1;
    t.messages[index]["recovery_focus"]["fixture_measurement"]["control"]["total"] = json!(7);
    assert!(advise(&t, Some(&root), 0.9).packet.pointer(field).is_none());
}
