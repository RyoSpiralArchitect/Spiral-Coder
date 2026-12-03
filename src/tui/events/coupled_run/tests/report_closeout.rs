use super::*;
use crate::tui::events::tests::{closeout_args, closeout_messages};

fn sse(content: serde_json::Value) -> String {
    format!("data: {content}\n\ndata: [DONE]\n\n")
}

#[tokio::test]
async fn headless_output_limit_handoff_uses_the_same_one_report_consumer() {
    for valid in [Report::Complete, Report::InvalidComplete] {
        headless_case(valid, "", "length", None).await;
    }
}

#[tokio::test]
async fn a_transport_rejected_done_repair_returns_to_coder_for_one_native_report() {
    headless_case(
        Report::Complete,
        r#"{"summary":"first","summary":"duplicate"}"#,
        "stop",
        None,
    )
    .await;
}

#[tokio::test]
async fn duplicate_keys_in_both_observer_answers_leave_one_native_report_with_all_proof() {
    // Neither rejected payload can supply a trusted suggested action, including
    // the repair's claim that `done` is appropriate. Only native proof can.
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/observer-report-closeout/duplicate-pair.json"
    ))
    .unwrap();
    let first = fixture["responses"][0].as_str().unwrap();
    let repair = fixture["responses"][1].as_str().unwrap();
    for valid in [Report::Complete, Report::InvalidComplete] {
        headless_case(valid, repair, "stop", Some(first)).await;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Report {
    Complete,
    InvalidComplete,
    CorrectBlocked,
    StillInvalid,
    ReflectedReference,
}

#[tokio::test]
async fn invalid_blocked_closeout_gets_at_most_one_model_authored_correction() {
    headless_case(Report::CorrectBlocked, "", "length", None).await;
}

#[tokio::test]
async fn a_report_can_reuse_a_past_checks_id_without_losing_its_one_correction() {
    headless_case(Report::StillInvalid, "", "length", None).await;
}

#[tokio::test]
async fn blocked_report_feedback_keeps_at_check_references_as_data() {
    headless_case(Report::ReflectedReference, "", "length", None).await;
}

async fn headless_case(
    outcome: Report,
    repair_text: &str,
    finish_reason: &str,
    initial_raw: Option<&str>,
) {
    let coder = MockServer::start();
    let observer = MockServer::start();
    let initial = coder.mock(|when, then| {
        when.method(POST).path("/chat/completions").matches(|r| !String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()).contains("one report-only request"));
        then.status(200).header("content-type", "text/event-stream").body(sse(json!({"choices":[{"delta":{"content":"The final authored report remains."},"finish_reason":"stop"}]})));
    });
    let mut done_args = closeout_args();
    let correcting = matches!(
        outcome,
        Report::CorrectBlocked | Report::StillInvalid | Report::ReflectedReference
    );
    if correcting {
        done_args["completed_acceptance"] = json!([]);
        done_args["remaining_acceptance"] = json!([
            "acceptance 1",
            "acceptance 2",
            "acceptance 3",
            "acceptance 4"
        ]);
        done_args["acceptance_evidence"] = json!([]);
        done_args["summary"] = json!("The requested coverage still needs a test.");
        done_args["next_steps"] =
            json!("Add the missing invalid encoding test and run the declared check.");
    }
    if outcome == Report::InvalidComplete {
        done_args["acceptance_evidence"]
            .as_array_mut()
            .unwrap()
            .truncate(2);
    }
    let report_id = if outcome == Report::StillInvalid {
        "current-check"
    } else {
        "closeout"
    };
    if outcome == Report::ReflectedReference {
        done_args["completed_acceptance"] = json!(["acceptance 1"]);
        done_args["remaining_acceptance"] = json!(["acceptance 2", "acceptance 3", "acceptance 4"]);
        done_args["acceptance_evidence"] =
            json!([{"criterion":"acceptance 1","command":"@note.txt"}]);
    }
    let report_call = coder.mock(|when, then| {
        when.method(POST).path("/chat/completions").body_contains("one report-only request").matches(|r| {
            let v: serde_json::Value=serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
            !r.body.as_ref().is_some_and(|b| String::from_utf8_lossy(b).contains("Correct your last blocked report")) &&
            v["tools"].as_array().is_some_and(|t| t.len()==1 && t[0]["function"]["name"]=="done")
        });
        then.status(200).header("content-type", "text/event-stream").body(sse(json!({"choices":[{"delta":{"content":"<impact>\nchanged: source.py and docs/usage.md repaired\nprogress: step 2 exact check passed\nremaining_gap: final report\n</impact>\n<think>\ngoal: Report current proof\nstep: 2\ntool: done\nrisk: inaccurate claims\ndoubt: none\nnext: finish report\nverify: retained native check\n</think>","tool_calls":[{"index":0,"id":report_id,"function":{"name":"done","arguments":done_args.to_string()}}]},"finish_reason":"stop"}]})));
    });
    let correction_call = coder.mock(|when, then| {
        let when = if outcome == Report::ReflectedReference { when.matches(|r| { let raw = String::from_utf8_lossy(r.body.as_deref().unwrap()); raw.contains("Acceptance check reference @note.txt") && !raw.contains("UNRELATED_FIXTURE_CONTENT") }) } else { when };
        when.method(POST).path("/chat/completions").body_contains("Correct your last blocked report")
            .body_contains("[Blocked report]").matches(|r| {
                let v: serde_json::Value = serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
                v["tools"].as_array().is_some_and(|tools| tools.len() == 1 && tools[0]["function"]["name"] == "done")
            });
        let mut corrected = done_args.clone();
        if outcome == Report::CorrectBlocked {
            corrected["summary"] = json!("The invalid encoding test is missing.\n\nTest coverage:\n- edges / invalid encoding: none");
        }
        then.status(200).header("content-type", "text/event-stream").body(sse(json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"correction","function":{"name":"done","arguments":corrected.to_string()}}]},"finish_reason":"tool_calls"}]})));
    });
    let invalid = observer.mock(|when, then| {
        when.method(POST).path("/chat/completions").matches(|r| !String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()).contains("Observer action repair: attempt"));
        let mut args=closeout_args();
        args["acceptance_evidence"].as_array_mut().unwrap().truncate(2);
        if finish_reason == "stop" {
            args["completed_acceptance"] = json!("expected an array");
        }
        let raw=initial_raw.map(str::to_owned).unwrap_or_else(||json!({"summary":"Report retained proof","suggestions":[{"kind":"done","confidence":0.95,"suggested_tool":"done","suggested_args":args}]}).to_string());
        then.status(200).header("content-type", "text/event-stream").body(sse(json!({"choices":[{"delta":{"content":raw},"finish_reason":"stop"}]})));
    });
    let limited = observer.mock(|when, then| {
        when.method(POST)
            .path("/chat/completions")
            .body_contains("Observer action repair: attempt");
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(sse(
                json!({"choices":[{"delta":{"content":repair_text},"finish_reason":finish_reason}]}),
            ));
    });
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("workspace");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("note.txt"), "UNRELATED_FIXTURE_CONTENT").unwrap();
    let mut messages = closeout_messages();
    if correcting {
        let root = messages[0]["content"].as_str().unwrap();
        let (goal, rest) = root.split_once("<task_requirements>").unwrap();
        let mut contract: serde_json::Value =
            serde_json::from_str(rest.split_once("</task_requirements>").unwrap().0.trim())
                .unwrap();
        contract["requirements"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id":"edges","description":"Cover empty input, absent input and invalid encoding.",
                "artifacts":[{"kind":"test","path":"source.py"}],
                "checks":[{"command":"python3 -B -S check.py"}]
            }));
        messages[0]["content"] = json!(format!(
            "{goal}<task_requirements>\n{contract}\n</task_requirements>"
        ));
    }
    let prompt = dir.path().join("prompt.txt");
    std::fs::write(&prompt, messages[0]["content"].as_str().unwrap()).unwrap();
    let seed = dir.path().join("seed.json");
    crate::agent_session::AgentSession::save_atomic(
        &seed,
        &crate::agent_session::AgentSession::new(None, None, None, None, messages),
    )
    .unwrap();
    let cli = crate::Cli::try_parse_from([
        "spiral-coder",
        "--provider",
        "openai",
        "--model",
        "offline",
        "--base-url",
        &coder.base_url(),
        "--api-key",
        "offline",
        "--timeout-seconds",
        "2",
    ])
    .unwrap();
    let cfg = cli.common.to_partial_config().resolve().unwrap();
    let mut obs = cfg.clone();
    obs.base_url = observer.base_url();
    obs.mode = crate::modes::Mode::Observer;
    let output = dir.path().join("run");
    let storage = crate::runtime_storage::RuntimeStorage::create(&root, &output).unwrap();
    crate::runtime_storage::scope(
        Some(storage),
        run_owned(
            Args {
                tool_root: root,
                prompt_file: prompt,
                out_dir: output.clone(),
                max_requests: 10,
                observer_reserved_requests: 3,
                transport_repair_requests: 4,
                iterations: 1,
                seed_session: Some(seed),
                follow_up_session: None,
                without_observer: false,
                observer: roles::ObserverArgs::default(),
                coder_chunk_requests: Some(1),
                case_spec: None,
                evaluate_only: false,
            },
            roles::ResolvedRoles {
                coder: cfg,
                observer: Some(obs),
                observer_max_tokens: None,
            },
        ),
    )
    .await
    .unwrap();
    initial.assert_hits(1);
    report_call.assert_hits(1);
    invalid.assert_hits(1);
    limited.assert_hits(1);
    correction_call.assert_hits(usize::from(correcting));
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output.join("report.json")).unwrap()).unwrap();
    let termination = match outcome {
        Report::Complete => "completed",
        Report::CorrectBlocked => "blocked",
        Report::InvalidComplete | Report::StillInvalid | Report::ReflectedReference => {
            "report_incomplete"
        }
    };
    assert_eq!(report["completed"], outcome == Report::Complete, "{report}");
    assert_eq!(
        report["termination"],
        termination,
        "{}",
        report["execution"]["actions"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
    );
    if correcting {
        let actions = report["execution"]["actions"].as_array().unwrap();
        let refused = actions
            .iter()
            .find(|a| a["call_id"] == report_id && a["tool"] == "done")
            .unwrap();
        assert!(refused["result"].as_str().unwrap().contains(
            if outcome == Report::ReflectedReference {
                "Acceptance check reference @note.txt"
            } else {
                "add a Test coverage: section"
            }
        ));
        assert_eq!(refused["executed"], false);
        if outcome == Report::CorrectBlocked {
            assert_eq!(actions.last().unwrap()["result"], "OK: blocked");
        }
    }
    assert_eq!(report["report_closeout_attempted"], true);
    assert_eq!(
        report["role_requests"],
        json!({"coder":2 + usize::from(correcting),"observer":2})
    );
    for request in &report["work"]["requests"].as_array().unwrap()[3..] {
        assert_eq!(request["purpose"], "report_closeout");
    }
    assert!(
        report["work"]["assists"].as_array().unwrap().is_empty(),
        "rejected Observer advice is not an accepted assist"
    );
}
