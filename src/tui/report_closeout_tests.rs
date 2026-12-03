const CLOSEOUT_CHECK: &str = "python3 -B -S check.py";

pub(super) fn closeout_messages() -> Vec<serde_json::Value> {
    let goal = format!("Repair source.py and docs/usage.md. Final answer must include `handoff-ready`.\n<task_requirements>\n{}\n</task_requirements>", json!({"version":1,"requirements":[{"id":"repair","description":"Repair source and docs","artifacts":[{"path":"source.py","kind":"source"},{"path":"docs/usage.md","kind":"documentation"}],"checks":[{"command":CLOSEOUT_CHECK}]}]}));
    let mut messages = vec![json!({"role":"user","content":goal}), json!({"role":"assistant","accepted_plan":{"goal":"Repair source.py and docs/usage.md","steps":["Repair source and docs","Verify and report"],"acceptance_criteria":["Source is repaired","Docs explain behavior","Exact check passes","Report is accurate"],"risks":"regression","assumptions":"check exists"}})];
    for (id, tool, args, result) in [
        ("source-edit", "patch_file", json!({"path":"source.py"}), "OK: patched 'source.py'"),
        ("docs-edit", "patch_file", json!({"path":"docs/usage.md"}), "OK: patched 'docs/usage.md'"),
        ("current-check", "exec", json!({"command":CLOSEOUT_CHECK}), "OK (exit_code: 0)"),
    ] {
        messages.extend([json!({"role":"assistant","tool_calls":[{"id":id,"type":"function","function":{"name":tool,"arguments":args.to_string()}}]}),json!({"role":"tool","tool_call_id":id,"content":result})]);
    }
    messages
}

pub(super) fn closeout_args() -> serde_json::Value {
    json!({"summary":"handoff-ready: repaired source.py and docs/usage.md; the exact check passed.", "completed_acceptance":["acceptance 1","acceptance 2","acceptance 3","acceptance 4"], "remaining_acceptance":[], "acceptance_evidence":(1..=4).map(|i| json!({"criterion":format!("acceptance {i}"),"command":CLOSEOUT_CHECK})).collect::<Vec<_>>()})
}

fn closeout_app() -> (App, tempfile::TempDir) {
    let (mut app, root) = interaction_app();
    let messages = closeout_messages();
    let goal = messages[0]["content"].as_str().unwrap();
    app.tool_root = Some(root.path().display().to_string());
    app.coder_intent_anchor = Some(intent::apply_intent_update(None, intent::normalize_intent_update(goal,None),goal));
    app.work_budget = crate::work_budget::WorkBudget::new(goal, 10, None);
    app.coder.push_user(goal.into());
    app.coder.messages.push(msg(Role::Assistant,"[agent] iteration cap reached; authored report remains."));
    app.coder_completed = Some(false);
    app.project_test_cmd = Some(CLOSEOUT_CHECK.into());
    app.coder_session = Some(crate::agent_session::AgentSession::new(app.tool_root.clone(), None, app.tool_root.clone(), None, messages));
    (app, root)
}

#[test]
fn observer_done_vocabulary_matches_coder_in_tui_and_browser_without_rewriting_evidence() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/plan-revision/observer-incomplete-evidence.json")).unwrap();
    let raw = fixture["raw"].as_str().unwrap();
    let (mut app, _root) = closeout_app();
    app.tool_root = Some(".".into());
    let workspace = crate::exec::canonical_cwd(Some(".")).unwrap();
    let session = app.coder_session.as_mut().unwrap();
    session.messages[1]["accepted_plan"] = fixture["accepted_plan"].clone();
    let check = session.messages.iter_mut()
        .find(|m| m["tool_call_id"] == "current-check").unwrap();
    check["content"] = json!(format!("OK (exit_code: 0)\ncwd: {workspace}"));
    let messages = session.messages.clone();
    let tui = replay_observer_next_action_case(&mut app,"last-fail","incomplete_task",raw).unwrap();
    assert!(tui.pending_observer_hint.is_none());
    assert_eq!(tui.observer_raw_response, raw);
    assert!(tui.observer_repair_prompt.unwrap().contains("exactly once"));
    let mut browser_messages = messages;
    let check = browser_messages.iter_mut()
        .find(|m| m["tool_call_id"] == "current-check").unwrap();
    check["content"] = json!(format!("OK (exit_code: 0)\nduration_ms: 12\ncwd: {workspace}"));
    let browser = crate::observer_action::evaluate(crate::observer_action::Request {
        packet:json!({"tool_root":workspace,"task_obligations":{"acceptance_criteria":[{"reference":"invented"}]},"tool_argument_schemas":[{"name":"done","parameters":{}}]}),messages:browser_messages,test_command:Some(CLOSEOUT_CHECK.into()),lang:"en".into(),reason:"incomplete_task".into(),response:Some(raw.into()),final_summary:None,repair_native:false,
    });
    assert!(browser.issue.unwrap().contains("exactly once"));
    let done = |packet: &serde_json::Value| packet["tool_argument_schemas"].as_array().unwrap().iter().find(|s| s["name"]=="done").unwrap()["parameters"].clone();
    let props = done(&browser.packet)["properties"].clone();
    assert_eq!(done(&browser.packet), done(&tui.packet));
    assert_eq!(props["completed_acceptance"]["items"]["enum"], json!(["acceptance 1","acceptance 2","acceptance 3","acceptance 4"]));
    assert_eq!(props["acceptance_evidence"]["items"]["properties"]["command"]["enum"], json!(["patch_file(path=docs/usage.md)","@required-1"]));
    assert_eq!(browser.packet["task_obligations"]["citable_checks"][0]["command"], CLOSEOUT_CHECK);
    assert!(browser.packet["task_obligations"]["current_commands"].as_array().unwrap().contains(&json!(CLOSEOUT_CHECK)));
    assert!(props["summary"].get("default").is_none());
    assert!(tui.observer_prompt.contains("exactly one evidence row for every completed criterion"));
}

#[test]
fn report_closeout_requires_current_declared_proof_and_never_clears_missing_work() {
    for case in ["ready","missing_check","later_edit","human_steering","diagnosis","blocked","already_attempted","no_budget","refusal","pending_approval"] {
        let (mut app, _root) = closeout_app();
        match case {
            "missing_check" => { app.coder_session.as_mut().unwrap().messages.truncate(6); },
            "later_edit" => app.coder_session.as_mut().unwrap().messages.extend([json!({"role":"assistant","tool_calls":[{"id":"later","function":{"name":"patch_file","arguments":"{\"path\":\"source.py\"}"}}]}), json!({"role":"tool","tool_call_id":"later","content":"OK: patched 'source.py'"})]),
            "human_steering" => app.coder_session.as_mut().unwrap().messages.push(json!({"role":"user","content":"Repair a different bug"})),
            "diagnosis" => { app.coder_session.as_mut().unwrap().messages.last_mut().unwrap()["content"] = json!("FAILED (exit_code: 1)\nAssertionError: wrong result"); },
            "blocked" => app.coder_yield_reason = Some(super::super::coder_yield::CoderYieldReason::Blocked),
            "already_attempted" => app.report_closeout_attempted = true,
            "no_budget" => app.work_budget = crate::work_budget::WorkBudget::new("",0,None),
            "refusal" | "pending_approval" => app.coder_session.as_mut().unwrap().messages.extend([
                json!({"role":"assistant","tool_calls":[{"id":"approval","function":{"name":"exec","arguments":"{\"command\":\"echo pending\"}"}}]}),
                json!({"role":"tool","tool_call_id":"approval","content":if case=="refusal" { "REJECTED BY USER" } else { "Awaiting approval" }}),
            ]),
            _ => {},
        }
        let before = app.coder_session.as_ref().unwrap().messages.clone();
        assert_eq!(report_closeout::ready(&app, report_closeout::Reason::Verified),case=="ready","{case}");
        assert_eq!(before, app.coder_session.as_ref().unwrap().messages);
    }
}

async fn closeout_drain(app: &mut App, rx: &mut mpsc::Receiver<RequestEvent>, pane: PaneId) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while let Some(event) = rx.recv().await {
            let done = matches!(&event.payload, request_stream::Payload::Token(StreamToken::Done));
            request_stream::dispatch(event, app, pane);
            if done { break; }
        }
    }).await.unwrap();
}

#[tokio::test]
async fn output_limited_done_repair_allows_only_one_authored_report_and_no_automatic_loop() {
    use httpmock::prelude::*;
    for outcome in ["valid","wrong_evidence","mutation","stale"] {
        let server = MockServer::start();
        let (mut app, root) = closeout_app();
        std::fs::write(root.path().join("source.py"), "original content").unwrap();
        for cfg in [&mut app.coder_cfg,&mut app.observer_cfg] {
            cfg.base_url = server.base_url(); cfg.api_key=Some("offline".into()); cfg.timeout_seconds=3;
        }
        fn is_repair(r: &HttpMockRequest) -> bool { String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()).contains("Observer action repair: attempt") }
        let mut incomplete = closeout_args();
        incomplete["acceptance_evidence"].as_array_mut().unwrap().truncate(2);
        let first = server.mock(|when,then| {
            when.method(POST).path("/chat/completions").body_contains("intervention mode").matches(|r| !is_repair(r));
            let payload=json!({"choices":[{"delta":{"content":suggestion_response("done","done",incomplete)},"finish_reason":"stop"}]});
            then.status(200).header("content-type","text/event-stream").body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
        });
        let repair=server.mock(|when,then| {
            when.method(POST).path("/chat/completions").matches(is_repair);
            then.status(200).header("content-type","text/event-stream").body("data: {\"choices\":[{\"delta\":{\"content\":\"\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n");
        });
        let coder=server.mock(|when,then| {
            when.method(POST).path("/chat/completions").body_contains("one report-only request").matches(|r| {
                let body:serde_json::Value=serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
                body["tools"].as_array().is_some_and(|tools| tools.len()==1 && tools[0]["function"]["name"]=="done")
            });
            let mut args=closeout_args();
            if outcome=="wrong_evidence" { args["acceptance_evidence"].as_array_mut().unwrap().truncate(2); }
            let tool=if outcome=="mutation" { args=json!({"path":"source.py","content":"unsafe mutation"}); "write_file" } else {"done"};
            let content=format!("<impact>\nchanged: source.py and docs/usage.md repaired\nprogress: step 2 exact check passed after both edits\nremaining_gap: authored final report\n</impact>\n<think>\ngoal: Author the final report\nstep: 2\ntool: {tool}\nrisk: unsupported claims\ndoubt: none\nnext: report retained proof\nverify: existing exact check\n</think>");
            let payload=json!({"choices":[{"delta":{"content":content,"tool_calls":[{"index":0,"id":"closeout","function":{"name":tool,"arguments":args.to_string()}}]},"finish_reason":"stop"}]});
            then.status(200).header("content-type","text/event-stream").body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
        });
        let (obs_tx,mut obs_rx)=mpsc::channel(128);
        send_next_action_assist(&mut app,&obs_tx,"last-fail","incomplete_task").await;
        closeout_drain(&mut app,&mut obs_rx,PaneId::Observer).await;
        maybe_observer_action_repair(&mut app,&obs_tx).await;
        closeout_drain(&mut app,&mut obs_rx,PaneId::Observer).await;
        assert!(app.pending_observer_hint.is_none() && app.pending_observer_advice.is_none());
        assert_ne!(app.coder_completed,Some(true));
        if outcome=="stale" { app.coder_session.as_mut().unwrap().messages.push(json!({"role":"user","content":"A new task"})); }
        let (coder_tx,mut coder_rx)=mpsc::channel(256);
        assert_eq!(observer_request::maybe_report_closeout(&mut app,&coder_tx).await,outcome!="stale");
        if outcome!="stale" { closeout_drain(&mut app,&mut coder_rx,PaneId::Coder).await; }
        for _ in 0..3 {
            assert!(!observer_request::maybe_report_closeout(&mut app,&coder_tx).await);
            maybe_observer_action_repair(&mut app,&obs_tx).await;
            if outcome!="stale" { maybe_auto_next_action_assist(&mut app,&obs_tx).await; maybe_auto_observe(&mut app,&obs_tx).await; }
        }
        first.assert_hits(1); repair.assert_hits(1); coder.assert_hits(usize::from(outcome!="stale"));
        assert_eq!(app.coder_completed==Some(true),outcome=="valid","{outcome}: {:?}",app.coder.messages);
        assert_eq!(std::fs::read_to_string(root.path().join("source.py")).unwrap(),"original content");
        let work=serde_json::to_value(app.work_budget.snapshot()).unwrap();
        assert_eq!(work["requests"].as_array().unwrap().len(),if outcome=="stale" {2} else {3});
        assert_eq!(work["requests"][1]["status"],"output_limited");
        assert_eq!(work["requests"][1]["charge"],"task");
        if outcome!="stale" { assert_eq!(work["requests"][2]["purpose"],"report_closeout"); }
    }
}

#[tokio::test]
async fn malformed_clarification_can_spend_the_last_coder_seat_on_an_honest_blocked_report() {
    use httpmock::prelude::*;
    let server = MockServer::start();
    let (mut app, _root) = closeout_app();
    for cfg in [&mut app.coder_cfg, &mut app.observer_cfg] {
        cfg.base_url = server.base_url();
        cfg.api_key = Some("offline".into());
        cfg.timeout_seconds = 3;
    }
    let messages = &mut app.coder_session.as_mut().unwrap().messages;
    messages.truncate(messages.len() - 2); // The final check is still due.
    let task = crate::task_origin::root_user_text(messages);
    app.work_budget = crate::work_budget::WorkBudget::new(task, 6, None);
    app.work_budget.configure(crate::work_budget::BudgetPolicy {
        observer_reserved_requests: 3, transport_repair_limit: 2,
    }).unwrap();
    for _ in 0..2 { app.work_budget.begin("coder", &json!({})).unwrap().status("completed"); }
    let observer = server.mock(|when, then| {
        when.method(POST).path("/chat/completions").matches(|r| {
            !serde_json::from_slice::<serde_json::Value>(r.body.as_deref().unwrap()).unwrap()["tools"].is_array()
        });
        let raw = json!({"summary":"handoff","suggestions":[{"kind":"clarify","suggested_tool":null,
            "suggested_args":{},"reason":"The exact test is due.","confidence":0.95,"based_on":{"paths":["source.py"]}}]});
        let reply = json!({"choices":[{"delta":{"content":raw.to_string()},"finish_reason":"stop"}]});
        then.status(200).header("content-type","text/event-stream").body(format!("data: {reply}\n\ndata: [DONE]\n\n"));
    });
    let coder = server.mock(|when, then| {
        when.method(POST).path("/chat/completions").body_contains("one report-only request").matches(|r| {
            let v:serde_json::Value = serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
            v["tools"].as_array().is_some_and(|t| t.len()==1 && t[0]["function"]["name"]=="done")
        });
        let args=json!({"summary":"handoff-ready. The required exact check is still unverified.",
            "completed_acceptance":[],"remaining_acceptance":["acceptance 1","acceptance 2","acceptance 3","acceptance 4"],
            "acceptance_evidence":[],"next_steps":"Run the exact Python check on the edited files and report."});
        let text="<think>\ngoal: Report unfinished verification\nstep: 2\ntool: done\nrisk: unsupported completion\ndoubt: none\nnext: run the check\nverify: retained receipts\n</think>";
        let reply=json!({"choices":[{"delta":{"content":text,"tool_calls":[{"index":0,"id":"honest-blocked","type":"function","function":{"name":"done","arguments":args.to_string()}}]},"finish_reason":"stop"}]});
        then.status(200).header("content-type","text/event-stream").body(format!("data: {reply}\n\ndata: [DONE]\n\n"));
    });
    let (obs_tx, mut obs_rx) = mpsc::channel(128);
    send_next_action_assist(&mut app, &obs_tx, "last-fail", "incomplete_task").await;
    closeout_drain(&mut app, &mut obs_rx, PaneId::Observer).await;
    maybe_observer_action_repair(&mut app, &obs_tx).await;
    closeout_drain(&mut app, &mut obs_rx, PaneId::Observer).await;
    assert!(app.pending_observer_hint.is_none());
    let (tx, mut rx) = mpsc::channel(128);
    assert!(observer_request::maybe_report_closeout(&mut app, &tx).await);
    closeout_drain(&mut app, &mut rx, PaneId::Coder).await;
    observer.assert_hits(2);
    coder.assert_hits(1);
    assert_eq!(app.coder_yield_reason, Some(crate::tui::coder_yield::CoderYieldReason::Blocked));
    assert_ne!(app.coder_completed, Some(true));
    assert_eq!(app.work_budget.remaining_for("coder"), 0);
    assert_eq!(app.work_budget.remaining_for("observer"), 3);
}

#[tokio::test]
async fn semantically_rejected_repair_with_current_proof_returns_one_report_only_request() {
    // Sealed S26 round 6 shape: all exact checks were current, the Observer's first
    // answer had a duplicate JSON key, and its one repair proposed `done` with a
    // report the native gate rejected. Only the authored report remained.
    use httpmock::prelude::*;
    for proof in ["current", "check_pending"] {
        let server = MockServer::start();
        let (mut app, _root) = closeout_app();
        for cfg in [&mut app.coder_cfg, &mut app.observer_cfg] {
            cfg.base_url = server.base_url();
            cfg.api_key = Some("offline".into());
            cfg.timeout_seconds = 3;
        }
        if proof == "check_pending" {
            let messages = &mut app.coder_session.as_mut().unwrap().messages;
            messages.truncate(messages.len() - 2);
        }
        fn is_repair(r: &HttpMockRequest) -> bool {
            String::from_utf8_lossy(r.body.as_deref().unwrap_or_default())
                .contains("Observer action repair: attempt")
        }
        let first = server.mock(|when, then| {
            when.method(POST)
                .path("/chat/completions")
                .body_contains("intervention mode")
                .matches(|r| !is_repair(r));
            let payload = json!({"choices":[{"delta":{"content":"{\"summary\":\"rejected\",\"summary\":\"duplicate\"}"},"finish_reason":"stop"}]});
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
        });
        let mut unreported = closeout_args();
        unreported["summary"] =
            json!("Repaired source.py and docs/usage.md; the exact check passed.");
        let repair = server.mock(|when, then| {
            when.method(POST).path("/chat/completions").matches(is_repair);
            let payload = json!({"choices":[{"delta":{"content":suggestion_response("done","done",unreported.clone())},"finish_reason":"stop"}]});
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
        });
        let coder = server.mock(|when, then| {
            when.method(POST)
                .path("/chat/completions")
                .body_contains("one report-only request")
                .matches(|r| {
                    let body: serde_json::Value =
                        serde_json::from_slice(r.body.as_deref().unwrap()).unwrap();
                    body["tools"].as_array().is_some_and(|tools| {
                        tools.len() == 1 && tools[0]["function"]["name"] == "done"
                    })
                });
            let content = "<impact>\nchanged: source.py and docs/usage.md repaired\nprogress: step 2 exact check passed after both edits\nremaining_gap: authored final report\n</impact>\n<think>\ngoal: Author the final report\nstep: 2\ntool: done\nrisk: unsupported claims\ndoubt: none\nnext: report retained proof\nverify: existing exact check\n</think>";
            let payload = json!({"choices":[{"delta":{"content":content,"tool_calls":[{"index":0,"id":"closeout","function":{"name":"done","arguments":closeout_args().to_string()}}]},"finish_reason":"stop"}]});
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
        });
        let (obs_tx, mut obs_rx) = mpsc::channel(128);
        send_next_action_assist(&mut app, &obs_tx, "last-fail", "incomplete_task").await;
        closeout_drain(&mut app, &mut obs_rx, PaneId::Observer).await;
        maybe_observer_action_repair(&mut app, &obs_tx).await;
        closeout_drain(&mut app, &mut obs_rx, PaneId::Observer).await;
        assert!(app.pending_observer_hint.is_none() && app.pending_observer_advice.is_none());
        let (coder_tx, mut coder_rx) = mpsc::channel(256);
        let admitted = observer_request::maybe_report_closeout(&mut app, &coder_tx).await;
        assert_eq!(admitted, proof == "current", "{proof}");
        if admitted {
            closeout_drain(&mut app, &mut coder_rx, PaneId::Coder).await;
        }
        first.assert_hits(1);
        repair.assert_hits(1);
        coder.assert_hits(usize::from(proof == "current"));
        assert_eq!(app.coder_completed == Some(true), proof == "current", "{proof}");
        assert!(!observer_request::maybe_report_closeout(&mut app, &coder_tx).await);
    }
}

#[tokio::test]
async fn report_only_closeout_is_not_held_by_the_authored_test_review() {
    // The authored-test review needs room to edit tests and resubmit `done`. A
    // report-only closeout has one wire attempt and only `done`, so its accepted
    // report must not be traded for a review it cannot act on.
    use httpmock::prelude::*;
    let server = MockServer::start();
    let (mut app, _root) = closeout_app();
    for cfg in [&mut app.coder_cfg, &mut app.observer_cfg] {
        cfg.base_url = server.base_url();
        cfg.api_key = Some("offline".into());
        cfg.timeout_seconds = 3;
    }
    let goal = format!("Repair source.py and docs/usage.md. Final answer must include `handoff-ready`.\n<task_requirements>\n{}\n</task_requirements>", json!({"version":1,"requirements":[
        {"id":"repair","description":"Repair source and docs","artifacts":[{"path":"source.py","kind":"source"},{"path":"docs/usage.md","kind":"documentation"},{"path":"tests/test_source.py","kind":"test"}],"checks":[{"command":CLOSEOUT_CHECK}]},
        {"id":"edge","description":"Reject the contradictory record","artifacts":[{"path":"source.py","kind":"source"},{"path":"tests/test_source.py","kind":"test"}],"checks":[{"command":CLOSEOUT_CHECK}]}]}));
    {
        let messages = &mut app.coder_session.as_mut().unwrap().messages;
        messages[0]["content"] = json!(goal);
        let check = messages.split_off(messages.len() - 2);
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":"tests-edit","type":"function","function":{"name":"patch_file","arguments":json!({"path":"tests/test_source.py"}).to_string()}}]}),
            json!({"role":"tool","tool_call_id":"tests-edit","content":"OK: patched 'tests/test_source.py'"}),
        ]);
        messages.extend(check);
    }
    app.coder.messages[0].content = goal.clone();
    app.coder_intent_anchor = Some(intent::apply_intent_update(
        None,
        intent::normalize_intent_update(&goal, None),
        &goal,
    ));
    app.work_budget = crate::work_budget::WorkBudget::new(&goal, 10, None);
    fn is_repair(r: &HttpMockRequest) -> bool {
        String::from_utf8_lossy(r.body.as_deref().unwrap_or_default())
            .contains("Observer action repair: attempt")
    }
    let _first = server.mock(|when, then| {
        when.method(POST)
            .path("/chat/completions")
            .body_contains("intervention mode")
            .matches(|r| !is_repair(r));
        let payload = json!({"choices":[{"delta":{"content":"{\"summary\":\"rejected\",\"summary\":\"duplicate\"}"},"finish_reason":"stop"}]});
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
    });
    let _repair = server.mock(|when, then| {
        when.method(POST).path("/chat/completions").matches(is_repair);
        let payload = json!({"choices":[{"delta":{"content":"{\"summary\":\"a\",\"summary\":\"b\"}"},"finish_reason":"stop"}]});
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
    });
    let coder = server.mock(|when, then| {
        when.method(POST)
            .path("/chat/completions")
            .body_contains("one report-only request");
        let content = "<think>\ngoal: Author the final report\nstep: 2\ntool: done\nrisk: unsupported claims\ndoubt: none\nnext: report retained proof\nverify: existing exact check\n</think>";
        let payload = json!({"choices":[{"delta":{"content":content,"tool_calls":[{"index":0,"id":"closeout","function":{"name":"done","arguments":closeout_args().to_string()}}]},"finish_reason":"stop"}]});
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(format!("data: {payload}\n\ndata: [DONE]\n\n"));
    });
    let (obs_tx, mut obs_rx) = mpsc::channel(128);
    send_next_action_assist(&mut app, &obs_tx, "last-fail", "incomplete_task").await;
    closeout_drain(&mut app, &mut obs_rx, PaneId::Observer).await;
    maybe_observer_action_repair(&mut app, &obs_tx).await;
    closeout_drain(&mut app, &mut obs_rx, PaneId::Observer).await;
    let (coder_tx, mut coder_rx) = mpsc::channel(256);
    assert!(observer_request::maybe_report_closeout(&mut app, &coder_tx).await);
    closeout_drain(&mut app, &mut coder_rx, PaneId::Coder).await;
    coder.assert_hits(1);
    let session = &app.coder_session.as_ref().unwrap().messages;
    assert!(!session.iter().any(|m| m["content"]
        .as_str()
        .is_some_and(|c| c.contains("[Authored-test closeout]"))));
    assert_eq!(app.coder_completed, Some(true), "{:?}", app.coder.messages);
}

#[tokio::test]
async fn coverage_map_follows_the_authored_test_review_once_through_done_dispatch() {
    // First claim: the authored-test review. Second claim without a map: one
    // coverage-map return. Third claim with a map of current tests: accepted.
    use httpmock::prelude::*;
    let server = MockServer::start();
    let (mut app, root) = closeout_app();
    app.coder_cfg.base_url = server.base_url();
    app.coder_cfg.api_key = Some("offline".into());
    app.coder_cfg.timeout_seconds = 5;
    std::fs::create_dir_all(root.path().join("tests")).unwrap();
    std::fs::write(
        root.path().join("tests/test_source.py"),
        "def test_repair():\n    pass\n\ndef test_edge():\n    pass\n",
    )
    .unwrap();
    let goal = format!("Repair source.py and docs/usage.md. Final answer must include `handoff-ready`.\n<task_requirements>\n{}\n</task_requirements>", json!({"version":1,"requirements":[
        {"id":"repair","description":"Repair source and docs","artifacts":[{"path":"source.py","kind":"source"},{"path":"docs/usage.md","kind":"documentation"},{"path":"tests/test_source.py","kind":"test"}],"checks":[{"command":CLOSEOUT_CHECK}]},
        {"id":"edge","description":"Reject the contradictory record","artifacts":[{"path":"source.py","kind":"source"},{"path":"tests/test_source.py","kind":"test"}],"checks":[{"command":CLOSEOUT_CHECK}]}]}));
    {
        let messages = &mut app.coder_session.as_mut().unwrap().messages;
        messages[0]["content"] = json!(goal);
        let check = messages.split_off(messages.len() - 2);
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":"tests-edit","type":"function","function":{"name":"patch_file","arguments":json!({"path":"tests/test_source.py"}).to_string()}}]}),
            json!({"role":"tool","tool_call_id":"tests-edit","content":"OK: patched 'tests/test_source.py'"}),
        ]);
        messages.extend(check);
    }
    app.coder.messages[0].content = goal.clone();
    app.coder_intent_anchor = Some(intent::apply_intent_update(
        None,
        intent::normalize_intent_update(&goal, None),
        &goal,
    ));
    app.work_budget = crate::work_budget::WorkBudget::new(&goal, 10, None);
    fn body(r: &HttpMockRequest) -> String {
        String::from_utf8_lossy(r.body.as_deref().unwrap_or_default()).into_owned()
    }
    fn done(id: &str, summary: &str) -> String {
        let mut args = closeout_args();
        args["summary"] = json!(summary);
        let content = "<think>\ngoal: Author the final report\nstep: 2\ntool: done\nrisk: unsupported claims\ndoubt: none\nnext: report retained proof\nverify: existing exact check\n</think>";
        let payload = json!({"choices":[{"delta":{"content":content,"tool_calls":[{"index":0,"id":id,"function":{"name":"done","arguments":args.to_string()}}]},"finish_reason":"stop"}]});
        format!("data: {payload}\n\ndata: [DONE]\n\n")
    }
    let summary = closeout_args()["summary"].as_str().unwrap().to_owned();
    let first = server.mock(|when, then| {
        when.method(POST)
            .path("/chat/completions")
            .matches(|r| !body(r).contains("[Authored-test closeout]"));
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(done("claim-1", &summary));
    });
    let unmapped = server.mock(|when, then| {
        when.method(POST).path("/chat/completions").matches(|r| {
            let b = body(r);
            b.contains("[Authored-test closeout]") && !b.contains("[Test coverage map]")
        });
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(done(
                "claim-2",
                &format!("{summary}\nBoth tests exercise their requirements."),
            ));
    });
    let mapped = server.mock(|when, then| {
        when.method(POST)
            .path("/chat/completions")
            .matches(|r| body(r).contains("[Test coverage map]"));
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(done(
                "claim-3",
                &format!("{summary}\n\nTest coverage:\n- repair: `test_repair`\n- edge: `test_edge`"),
            ));
    });
    let (tx, mut rx) = mpsc::channel(256);
    send_coder_input(
        &mut app,
        &tx,
        "Continue.".into(),
        CoderInput::RuntimeContinuation,
    )
    .await;
    closeout_drain(&mut app, &mut rx, PaneId::Coder).await;
    first.assert_hits(1);
    unmapped.assert_hits(1);
    mapped.assert_hits(1);
    assert_eq!(app.coder_completed, Some(true), "{:?}", app.coder.messages);
    let session = &app.coder_session.as_ref().unwrap().messages;
    let count = |marker: &str| {
        session
            .iter()
            .filter(|m| m["role"] == "tool" && m["content"].as_str().is_some_and(|c| c.contains(marker)))
            .count()
    };
    assert_eq!(count("[Authored-test closeout]"), 1);
    assert_eq!(count("[Test coverage map]"), 1);
    assert!(session
        .iter()
        .any(|m| m["tool_call_id"] == "claim-3" && m["content"] == "OK: done"));
}

#[tokio::test]
async fn report_correction_waits_for_idle_and_uses_only_this_generations_refusal() {
    use httpmock::prelude::*;
    let server = MockServer::start();
    let correction = server.mock(|when, then| {
        when.method(POST).path("/chat/completions").body_contains("Current refusal");
        then.status(200).header("content-type", "text/event-stream")
            .body("data: {\"choices\":[{\"delta\":{\"content\":\"No report.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n");
    });
    let (mut app, _root) = closeout_app();
    app.coder_cfg.base_url = server.base_url();
    app.coder_cfg.api_key = Some("offline".into());
    app.coder_generation = 2;
    app.report_closeout_attempted = true;
    app.work_budget.with_report_closeout().begin("coder", &json!({})).unwrap().status("completed");
    let (tx, mut rx) = mpsc::channel(256);

    // A saved refusal can survive process restart, independent of the latest delivery.
    app.coder_session.as_mut().unwrap().messages.extend([
        json!({"role":"assistant","tool_calls":[{"id":"stale","function":{"name":"done","arguments":"{}"}}]}),
        json!({"role":"tool","tool_call_id":"stale","content":"GOVERNOR BLOCKED\n[Blocked report] Old refusal"}),
    ]);
    let refusal = |generation| RequestEvent { generation, payload: request_stream::Payload::Token(
        StreamToken::Telemetry(crate::streaming::TelemetryEvent {
            event: "report_closeout_refused".into(), data: json!({"request_cursor":0,"feedback":"[Blocked report] Current refusal"})
        })) };
    request_stream::dispatch(refusal(1), &mut app, PaneId::Coder);
    assert!(!report_closeout::maybe_correct(&mut app, &tx).await);

    app.observer.streaming = true;
    request_stream::dispatch(refusal(2), &mut app, PaneId::Coder);
    assert!(!report_closeout::maybe_correct(&mut app, &tx).await);
    app.work_budget.begin("observer", &json!({})).unwrap().status("completed");
    app.observer.finish_stream();
    assert!(report_closeout::maybe_correct(&mut app, &tx).await);
    closeout_drain(&mut app, &mut rx, PaneId::Coder).await;
    assert!(!report_closeout::maybe_correct(&mut app, &tx).await);
    correction.assert_hits(1);
    assert_eq!(app.work_budget.snapshot().requests.len(), 3);
}
