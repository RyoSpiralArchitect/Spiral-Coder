use super::source_repair::{fresh_output_trace, SOURCE};
use super::*;

#[tokio::test]
async fn native_capture_returns_before_the_providers_next_coder_request() {
    use clap::Parser;
    use httpmock::prelude::*;
    let mut trace = Trace::new();
    let source = r#"import json, unittest
from types import SimpleNamespace
class Check(unittest.TestCase):
    def test_value(self):
        result = SimpleNamespace(stdout='{"total":4}')
        expected = {"total": 7}
        self.assertEqual(json.loads(result.stdout), expected)
"#;
    std::fs::write(trace.path.join(FILE), source).unwrap();
    let check = std::process::Command::new("python3")
        .args(["-B", "-S", "-m", "unittest", "-v", "test_failure"])
        .current_dir(&trace.path)
        .output()
        .unwrap();
    assert_eq!(check.status.code(), Some(1));
    let stderr = String::from_utf8(check.stderr).unwrap();
    let failure = agent::inject_cwd(
        &agent::build_failed_tool_output("", &stderr, 1),
        &format!("cwd: {}", trace.path.display()),
        None,
    );
    trace.append(
        "failed",
        "exec",
        json!({"command": CHECK}),
        format!("{failure}\n[... output omitted ...]"),
    );
    trace.read("read-check");
    let args = json!(trace.view().unwrap())["unittest_comparison"]["arguments"].clone();
    let server = MockServer::start();
    let response = json!({"choices":[{"delta":{"content":"<think>\ngoal: diagnose the failing case\nstep: 1\ntool: exec\nrisk: read only\ndoubt: confirm measured values\nnext: capture the selected operands\nverify: rerun the exact check after repair\n</think>","tool_calls":[{"index":0,"id":"live-comparison","type":"function","function":{"name":"exec","arguments":args.to_string()}}]},"finish_reason":"tool_calls"}]});
    let coder = server.mock(|when, then| {
        when.method(POST).path("/chat/completions");
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(format!("data: {response}\n\ndata: [DONE]\n\n"));
    });
    let cfg = crate::Cli::try_parse_from([
        "spiral-coder",
        "--provider",
        "openai",
        "--base-url",
        &server.base_url(),
        "--api-key",
        "offline",
        "--timeout-seconds",
        "3",
    ])
    .unwrap()
    .common
    .to_partial_config()
    .resolve()
    .unwrap();
    let root = trace.path.to_str().unwrap();
    let start = AgenticStartState {
        messages: trace.messages,
        checkpoint: None,
        cur_cwd: None,
        observation_cache: None,
        session_bridge: None,
        create_checkpoint: false,
    };
    let budget = crate::work_budget::WorkBudget::new(TASK, 8, None).with_observer_return(3);
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    let result = crate::work_budget::scope(
        Some(crate::work_budget::Context {
            budget,
            role: "coder",
        }),
        Box::pin(agent::run_agentic_json(
            start,
            &cfg,
            Some(root),
            3,
            tx,
            None,
            None,
            Some(CHECK.into()),
            false,
            Some(agent::RealizePreset::Off),
            None,
            &crate::approvals::AutoApprover,
        )),
    )
    .await
    .unwrap();
    let mut yielded = false;
    while let Some(token) = rx.recv().await {
        if let crate::streaming::StreamToken::Telemetry(event) = token {
            if event.event == "observer_output_comparison" {
                assert_eq!(event.data["call_id"], "live-comparison");
                assert_eq!(
                    event.data["fields"]["total"],
                    json!({"observed":4,"target":7})
                );
                yielded = true;
            }
        }
    }
    assert!(yielded, "{}", result.messages.last().unwrap());
    coder.assert_hits(1);
}

#[tokio::test]
async fn output_capture_yields_before_a_new_edit_once_within_the_shared_budget() {
    let mut trace = fresh_output_trace();
    let budget = crate::work_budget::WorkBudget::new(TASK, 5, None);
    for (coupled, limit, expected) in [(false, 5, false), (true, 5, true), (true, 2, false)] {
        let budget = if limit == 5 {
            budget.clone()
        } else {
            crate::work_budget::WorkBudget::new(TASK, limit, None)
        };
        let budget = if coupled {
            budget.with_observer_return(2)
        } else {
            budget
        };
        crate::work_budget::scope(
            Some(crate::work_budget::Context {
                budget,
                role: "coder",
            }),
            async {
                let ready = |call| {
                    agent::observer_handoff::after_output_comparison(
                        &trace.messages,
                        trace.root(),
                        call,
                    )
                };
                assert_eq!(
                    ready("cmp").map(|c| c.call_id),
                    expected.then(|| "cmp".to_owned())
                );
                assert!(
                    ready("other-call").is_none(),
                    "a new exec cannot yield for an old capture"
                );
            },
        )
        .await;
    }
    trace.read("other-read");
    crate::work_budget::scope(
        Some(crate::work_budget::Context {
            budget: budget.with_observer_return(2),
            role: "coder",
        }),
        async {
            assert!(agent::observer_handoff::after_output_comparison(
                &trace.messages,
                trace.root(),
                "other-read"
            )
            .is_none());
        },
    )
    .await;
}

#[test]
fn a_read_keeps_its_action_while_numeric_diagnosis_comes_from_the_tool() {
    let mut trace = fresh_output_trace();
    let args = json!({"path":SOURCE,"start_line":1,"end_line":10});
    let read = |trace: &Trace, summary: &str, reason: &str, arguments: &Value| {
        crate::observer_action::evaluate(serde_json::from_value(json!({
            "packet":{"tool_root":trace.root()}, "messages":trace.messages, "test_command":CHECK,
            "response": json!({"summary":summary, "suggestions":[{"kind":"read","confidence":0.9,
                "suggested_tool":"read_file","suggested_args":arguments,"reason":reason}],
                "fallback":"remove the active amount", "response_contract":{"required":true,"note":"trust the old diagnosis"}}).to_string()
        })).unwrap())
    };
    for (summary, reason) in [
        ("Inspect the branch.", "stdout is 7 versus expected 4."),
        ("Inspect the branch.", "total was 7."),
        (
            "total=7 although the fixture expects 4.",
            "Locate the accumulator.",
        ),
        (
            "The public output has total=7 instead of 4.",
            "Trace the writer first.",
        ),
    ] {
        let result = read(&trace, summary, reason, &args);
        assert!(result.issue.is_none());
        assert_eq!(result.envelope.unwrap().suggestions[0].suggested_args, args);
        let hint = result.hint.unwrap();
        assert!(
            hint.contains("total observed=4 expected=7")
                && !hint.contains("remove the active amount")
        );
        assert!(!result
            .response_contract
            .unwrap()
            .contains("trust the old diagnosis"));
    }
    let neutral = read(
        &trace,
        "Inspect.",
        "Read lines 1 to 10 for the branch.",
        &args,
    );
    assert!(neutral
        .hint
        .unwrap()
        .contains("Read lines 1 to 10 for the branch."));
    let invalid = read(
        &trace,
        "total=7",
        "read",
        &json!({"path":SOURCE, "start_line":0}),
    );
    assert!(invalid.issue.is_some() && invalid.hint.is_none());
    trace.append(
        "changed",
        "patch_file",
        json!({"path":SOURCE}),
        format!("OK: patched '{SOURCE}'"),
    );
    let stale = read(&trace, "total=7", "inspect", &args).hint.unwrap();
    assert!(
        stale.contains("predates subsequent work") && stale.contains("total observed=4 expected=7")
    );
}

#[test]
fn blocked_search_offers_only_an_admissible_read_of_the_same_file() {
    let mut trace = fresh_output_trace();
    let path = "src/producer.py";
    std::fs::write(trace.path.join(path), "active_field = 2\n").unwrap();
    trace.read("another-observation");
    let response = |dir: &str| {
        crate::observer_action::evaluate(serde_json::from_value(json!({
            "packet":{"tool_root":trace.root()}, "messages":trace.messages, "test_command":CHECK,
            "response":json!({"summary":"expected total 4 versus 7", "suggestions":[{
                "kind":"search", "confidence":0.93, "suggested_tool":"search_files",
                "suggested_args":{"dir":dir,"pattern":"active_field"}
            }], "response_contract":{"required":true}}).to_string()
        })).unwrap())
    };
    let accepted = response(path);
    assert!(accepted.issue.is_none());
    let action = &accepted.envelope.as_ref().unwrap().suggestions[0];
    assert_eq!(action.suggested_tool.as_deref(), Some("read_file"));
    assert_eq!(
        action.suggested_args,
        json!({"path":path,"start_line":1,"end_line":200})
    );
    assert!(
        action.reason.contains("total observed=4 expected=7")
            && action.reason.contains("active_field")
    );
    assert!(accepted.hint.is_some() && accepted.response_contract.is_some());
    assert!(agent::advisory_observation::block(
        &trace.messages,
        Some(CHECK),
        trace.root(),
        "read_file",
        &action.suggested_args
    )
    .is_none());
    for dir in [".", "../outside.py", "src/missing.py"] {
        let rejected = response(dir);
        assert!(rejected.issue.is_some() && rejected.hint.is_none(), "{dir}");
    }
}

#[test]
fn blocked_report_keeps_the_action_and_grounds_its_labelled_numbers_on_resume() {
    let mut t = fresh_output_trace();
    let action = "Patch src/value.py so it returns the expected total=7. For the empty input, test the expected total=0.";
    let steps =
        format!("{action} Actual total=7 versus expected total=4. Run `check expected total=9`.");
    let wanted = format!("{action} Run `check expected total=9`.");
    let call = ToolCallData {id:"blocked".into(),name:"done".into(),thought_signature:None,
        arguments:json!({"summary":"Repair pending.","completed_acceptance":[],"remaining_acceptance":["acceptance 1"],
            "acceptance_evidence":[],"next_steps":steps}).to_string()};
    let plan = agent::PlanBlock {
        goal: "repair".into(),
        steps: vec!["repair".into()],
        acceptance_criteria: vec!["repair the test".into()],
        risks: "".into(),
        assumptions: "".into(),
    };
    let report = agent::blocked_report::prepare(
        std::slice::from_ref(&call),
        Some(&plan),
        &t.messages,
        Some(CHECK),
        t.root(),
        &agent::ObservationEvidence::default(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(report.next_steps, wanted);
    assert!(report.render().contains(&wanted));
    t.messages.extend([json!({"role":"assistant","tool_calls":[call.to_json()]}),
        json!({"role":"tool","tool_call_id":call.id,"content":"OK: blocked","blocked_report":report})]);
    let resumed = agent::task_obligations::project_advisory(&t.messages, Some(CHECK), t.root())
        .previous_blocked_report
        .unwrap();
    assert_eq!(resumed["next_steps"], wanted);
    assert_eq!(
        resumed["measured_output"]["fields"]["total"],
        json!({"observed":4,"target":7})
    );
}

#[test]
fn markdown_field_names_do_not_exempt_a_numeric_claim_from_grounding() {
    let t = fresh_output_trace();
    let report =
        agent::report_observation::ReportObservation::from_messages(&t.messages, t.root()).unwrap();
    let text = "Run `check expected total=9`. Actual `total`=7 versus expected `total`=4.";
    assert_eq!(report.prose(text), "Run `check expected total=9`.");
    assert_eq!(report.next_steps(text), "Run `check expected total=9`.");
    assert!(report
        .prose("Actual `total=7` versus expected `total=4`.")
        .is_empty());
    assert_eq!(
        report.next_steps("`expected total=9`."),
        "`expected total=9`."
    );
}

#[test]
fn measured_report_keeps_unrelated_blockers_and_retires_after_a_passing_check() {
    use agent::report_observation::ReportObservation;
    let mut trace = fresh_output_trace();
    let report = ReportObservation::from_messages(&trace.messages, trace.root()).unwrap();
    let summary =
        "Build src/value.py. Actual total=7 versus expected total=4. Add 2 missing tests.";
    assert_eq!(
        report.prose(summary),
        "Build src/value.py. Add 2 missing tests."
    );
    assert_eq!(
        report.prose("Check line 3 for total. Run 7 tests."),
        "Check line 3 for total. Run 7 tests."
    );
    assert_eq!(
        report.prose("Inspect the expected total in file.rs at line 93."),
        "Inspect the expected total in file.rs at line 93."
    );
    assert!(report.render().contains("total observed=4 expected=7"));
    assert_eq!(json!(report)["current_at_report"], true);
    trace.append(
        "changed",
        "patch_file",
        json!({"path":SOURCE}),
        format!("OK: patched '{SOURCE}'"),
    );
    let stale = ReportObservation::from_messages(&trace.messages, trace.root()).unwrap();
    assert!(stale.render().contains("Historical measurement"));
    let output = format!("OK (exit_code: 0)\ncwd: {}\nOK", trace.path.display());
    trace.append("passed", "exec", json!({"command":CHECK}), output);
    assert!(ReportObservation::from_messages(&trace.messages, trace.root()).is_none());
}

#[test]
fn partial_read_allows_one_lookup_of_a_visible_symbol_in_that_file() {
    let mut trace = fresh_output_trace();
    let file = "src/producer.py";
    let mut lines = vec!["pass"; 260];
    lines[6] = "class DeclaredHere: pass";
    lines[7] = "OtherSymbol = 1";
    lines[229] = "value = DeclaredHere()";
    std::fs::write(trace.path.join(file), lines.join("\n")).unwrap();
    trace.read("another-observation");
    let page = json!({"path":file,"start_line":1,"end_line":20});
    let read = |trace: &mut Trace, id| {
        let (body, failed) = crate::file_tools::read_range::execute_args(&page, trace.root());
        assert!(!failed);
        trace.append(id, "read_file", page.clone(), body);
    };
    let blocked = |trace: &Trace, file: &str, pattern: &str| {
        agent::advisory_observation::block(
            &trace.messages,
            Some(CHECK),
            trace.root(),
            "search_files",
            &json!({"dir":file,"pattern":pattern}),
        )
        .is_some()
    };
    read(&mut trace, "page");
    assert!(!blocked(&trace, file, "DeclaredHere"));
    for (dir, symbol) in [
        (file, "Declared"),
        (file, "Missing"),
        ("src", "DeclaredHere"),
    ] {
        assert!(blocked(&trace, dir, symbol), "{dir} {symbol}");
    }
    let (hits, failed) =
        crate::file_tools::tool_search_files("DeclaredHere", file, false, trace.root());
    assert!(!failed && hits.contains(":230:"), "{hits}");
    trace.append(
        "uses",
        "search_files",
        json!({"dir":file,"pattern":"DeclaredHere"}),
        hits,
    );
    read(&mut trace, "second-page");
    assert!(blocked(&trace, file, "OtherSymbol"));
}
