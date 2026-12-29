use super::*;
use crate::tui::agent;
use httpmock::prelude::*;
use suggestion::explicit_response_decision;

const ACCEPT: &str = "[Observer response]\ndecision: accept\nreason: Inspect the selected file.";

fn offer() -> Dispatch {
    let envelope = serde_json::from_value(
        json!({"suggestions":[{"kind":"read","suggested_tool":"read_file",
        "suggested_args":{"path":"selected.txt"},"confidence":0.95}]}),
    )
    .unwrap();
    Dispatch::from_advice(&envelope).unwrap()
}

fn read(id: &str, path: &str) -> ToolCallData {
    ToolCallData {
        id: id.into(),
        name: "read_file".into(),
        arguments: json!({"path":path}).to_string(),
        thought_signature: None,
    }
}

#[test]
fn only_a_current_explicit_protocol_decision_can_choose_the_offer() {
    for text in [
        ACCEPT,
        "decision: accept",
        "\r\ndecision: accept\r\nreason: Use the current source.\r\n\r\n<plan>Repair the parser.</plan>\n<evidence>The source was read.</evidence>\n<think>Apply the bounded edit.</think>",
        "<observer_response>\ndecision: accept\n</observer_response>",
        "<observer_response_contract>\ndecision: accept\nreason: The observed schema supports the patch.\n</observer_response_contract>\n<plan>Patch, then verify.</plan>",
        "<plan>current work</plan>\n[Observer response]\ndecision: accept",
    ] {
        assert_eq!(explicit_response_decision(text), Some(ObserverResponseMode::Accept), "{text}");
    }
    for text in [
        "decision: accept or defer",
        "decision: accept\nreason: Inspect the target.\ndecision : override",
        "decision: accept\n[Observer response] defer",
        "decision: accept\nobserver_response: override",
        "decision: accept\n</observer_response>",
        "The previous Coder wrote:\ndecision: accept",
        "> decision: accept",
        "    decision: accept",
        "`decision: accept`",
        "```text\ndecision: accept\n```",
        "<think>decision: accept</think>",
        "<plan>A decision example follows.</plan>\ndecision: accept",
        "An example:\n[Observer response]\ndecision: accept",
        "    [Observer response]\n    decision: accept",
        "> [Observer response]\n> decision: accept",
        "```text\n[Observer response]\ndecision: accept\n```",
        "<think>\n[Observer response]\ndecision: accept\n</think>",
        "<observer_response>\ndecision: accept",
        "[Observer response] I do not accept",
        "[Observer response]\ndecision: accept\ndecision: override",
        "[Observer response]\ndecision: accept|override|defer",
        "<observer_response_contract>\ndecision: accept",
        "<observer_response_contract>\ndecision: accept\n</observer_response>",
        "<observer_response_contract required=\"true\">\ndecision: accept\n</observer_response_contract>",
        "<observer_response_contract>\n[Observer response]\ndecision: accept|override|defer\n</observer_response_contract>",
        "<observer_response_contract>\ndecision: accept\n</observer_response_contract>\n<observer_response>\ndecision: defer\n</observer_response>",
        "Quoted contract:\n<observer_response_contract>\ndecision: accept\n</observer_response_contract>",
        "<plan>\n<observer_response_contract>\ndecision: accept\n</observer_response_contract>\n</plan>",
    ] {
        assert_eq!(explicit_response_decision(text), None, "{text}");
    }
    for mode in [ObserverResponseMode::Override, ObserverResponseMode::Defer] {
        let decision = format!("decision: {}", mode.label());
        for reply in [
            decision.clone(),
            format!("[Observer response]\n{decision}"),
            format!("<observer_response_contract>\n{decision}\n</observer_response_contract>"),
        ] {
            assert_eq!(explicit_response_decision(&reply), Some(mode));
        }
    }
}

#[test]
fn incomplete_turns_restricted_schema_and_signed_conflicts_never_dispatch() {
    let offer = offer();
    let menu = json!([agent::read_file_tool_def()]);
    let wrong = read("wire", "other.txt");
    for finish in [
        "",
        "length",
        "content_filter",
        "function_call_filter: MALFORMED_FUNCTION_CALL",
    ] {
        assert!(offer
            .select(
                Some(ObserverResponseMode::Accept),
                &[],
                &menu,
                finish,
                "",
                "fresh"
            )
            .is_err());
    }
    let mut restricted = menu.clone();
    restricted[0]["function"]["parameters"]["properties"]["path"]["enum"] = json!(["current.rs"]);
    assert!(offer
        .select(
            Some(ObserverResponseMode::Accept),
            &[],
            &restricted,
            "stop",
            "",
            "fresh"
        )
        .is_err());
    assert!(offer
        .select(
            Some(ObserverResponseMode::Accept),
            &[],
            &json!([agent::done_tool_def("")]),
            "stop",
            "",
            "fresh"
        )
        .is_err());
    for url in ["https://generativelanguage.googleapis.com/v1beta/openai"] {
        assert!(offer
            .select(
                Some(ObserverResponseMode::Accept),
                &[wrong.clone()],
                &menu,
                "tool_calls",
                url,
                "fresh"
            )
            .is_err());
    }
    let mut signed = read("signed", "selected.txt");
    signed.thought_signature = provider_metadata::ThoughtSignature::from_call(
        &json!({"extra_content":{"google":{"thought_signature":"opaque"}}}),
    )
    .unwrap();
    let kept = offer
        .select(
            Some(ObserverResponseMode::Accept),
            &[signed.clone()],
            &menu,
            "tool_calls",
            "",
            "fresh",
        )
        .unwrap()
        .unwrap();
    assert_eq!(kept.call.to_json(), signed.to_json());
    assert!(offer
        .select(
            Some(ObserverResponseMode::Accept),
            &[wrong.clone(), signed],
            &menu,
            "tool_calls",
            "",
            "fresh"
        )
        .is_err());
    for (kind, tool, confidence, args) in [
        ("done", "done", 0.98, json!({})),
        ("read", "read_file", 0.74, json!({"path":"a"})),
        ("read", "patch_file", 0.97, json!({"path":"a"})),
    ] {
        let envelope =
            serde_json::from_value(json!({"suggestions":[{"kind":kind,"suggested_tool":tool,
            "suggested_args":args,"confidence":confidence}]}))
            .unwrap();
        assert!(Dispatch::from_advice(&envelope).is_none());
    }
}

fn response(text: &str, calls: &[ToolCallData]) -> String {
    let raw: Vec<_> = calls
        .iter()
        .enumerate()
        .map(|(index, c)| {
            let mut v = c.to_json();
            v["index"] = json!(index);
            v
        })
        .collect();
    let delta = if raw.is_empty() {
        json!({"content":text})
    } else {
        json!({"content":text,"tool_calls":raw})
    };
    let reason = if raw.is_empty() { "stop" } else { "tool_calls" };
    format!(
        "data: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"delta":delta,"finish_reason":reason}]})
    )
}

#[tokio::test]
async fn selected_edit_still_needs_current_native_evidence() {
    let server = MockServer::start();
    let text = format!("{ACCEPT}\n<think>\ngoal: Fix selected.txt\nstep: 1\ntool: patch_file\nrisk: wrong bytes\ndoubt: location\nnext: edit selected.txt\nverify: read selected.txt\n</think>");
    server.mock(|when, then| {
        when.method(POST).path("/chat/completions");
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(response(&text, &[]));
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("selected.txt"), "old").unwrap();
    let envelope = serde_json::from_value(json!({"suggestions":[{"kind":"edit","suggested_tool":"patch_file",
        "suggested_args":{"path":"selected.txt","search":"old","replace":"new"},"confidence":0.95}]})).unwrap();
    let history = vec![
        json!({"role":"user","content":"Fix selected.txt."}),
        json!({"role":"assistant","accepted_plan":{"goal":"Fix selected.txt","steps":["Change selected.txt","Read it back"],
            "acceptance_criteria":["Requested file is fixed"],"risks":"wrong bytes","assumptions":"file exists"}}),
    ];
    let start = agent::AgenticStartState {
        messages: history,
        checkpoint: None,
        cur_cwd: None,
        observation_cache: None,
        session_bridge: None,
        create_checkpoint: false,
    };
    let cfg = agent::check_catalog_tests::mock_config(&server);
    let (tx, _rx) = tokio::sync::mpsc::channel(512);
    let result = super::super::scope(
        None,
        Dispatch::from_advice(&envelope),
        Box::pin(agent::run_agentic_json(
            start,
            &cfg,
            dir.path().to_str(),
            1,
            tx,
            None,
            None,
            None,
            true,
            Some(agent::RealizePreset::Off),
            None,
            &crate::approvals::AutoApprover,
        )),
    )
    .await
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("selected.txt")).unwrap(),
        "old"
    );
    let receipt = result
        .messages
        .iter()
        .find_map(|m| m.get("observer_dispatch"))
        .expect("selected turn");
    assert!(
        result.messages.iter().any(|m| m["role"] == "tool"
            && m["tool_call_id"] == receipt["selected_call_id"]
            && m["content"].as_str().is_some_and(|c| c.contains("BLOCKED"))),
        "{:?}",
        result.messages
    );
}

#[tokio::test]
async fn selected_native_read_is_first_and_once_with_omitted_wrong_or_parallel_calls() {
    for calls in [
        vec![],
        vec![read("wrong", "other.txt")],
        vec![read("wrong", "other.txt"), read("exact", "selected.txt")],
    ] {
        let server = MockServer::start();
        let think = "<think>\ngoal: Inspect both files\nstep: 1\ntool: read_file\nrisk: wrong path\ndoubt: unknown contents\nnext: read the requested file\nverify: inspect its bytes\n</think>";
        let text = format!("decision: accept\nreason: Inspect the selected file.\n\n{think}");
        let first = server.mock(|when, then| {
            when.method(POST)
                .path("/chat/completions")
                .body_contains("ONCE_DECISION")
                .body_contains("exactly these arguments")
                .matches(|r| {
                    !String::from_utf8_lossy(r.body.as_deref().unwrap_or_default())
                        .contains("selected_marker")
                });
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(response(&text, &calls));
        });
        let second = server.mock(|when, then| {
            when.method(POST)
                .path("/chat/completions")
                .body_contains("selected_marker")
                .body_contains("RETAIN_ADVICE")
                .matches(|r| {
                    let body = String::from_utf8_lossy(r.body.as_deref().unwrap_or_default());
                    ![
                        "ONCE_DECISION",
                        "exactly these arguments",
                        "Accept to select",
                    ]
                    .iter()
                    .any(|phrase| body.contains(phrase))
                });
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(response(&text, &[read("second", "other.txt")]));
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("selected.txt"), "selected_marker").unwrap();
        std::fs::write(dir.path().join("other.txt"), "other_marker").unwrap();
        let mut history =
            vec![json!({"role":"user","content":"Inspect both files selected.txt and other.txt."})];
        history.extend(super::super::read_offer_rows(true));
        history.push(
            json!({"role":"assistant","accepted_plan":{"goal":"Inspect both files","steps":["Read selected.txt", "Read other.txt"],
                "acceptance_criteria":["Both files were inspected"],"risks":"wrong path","assumptions":"files exist"}}),
        );
        let start = agent::AgenticStartState {
            messages: history,
            checkpoint: None,
            cur_cwd: None,
            observation_cache: None,
            session_bridge: None,
            create_checkpoint: false,
        };
        let (tx, _rx) = tokio::sync::mpsc::channel(512);
        let cfg = agent::check_catalog_tests::mock_config(&server);
        let result = super::super::scope(
            None,
            Some(offer()),
            Box::pin(agent::run_agentic_json(
                start,
                &cfg,
                dir.path().to_str(),
                2,
                tx,
                None,
                None,
                None,
                true,
                Some(agent::RealizePreset::Off),
                None,
                &crate::approvals::AutoApprover,
            )),
        )
        .await
        .unwrap();
        assert_eq!(
            (first.hits(), second.hits()),
            (1, 1),
            "{:?}",
            result.messages
        );
        let selected: Vec<_> = result
            .messages
            .iter()
            .filter(|m| m.get("observer_dispatch").is_some())
            .collect();
        assert!(result.messages.iter().any(|m| m["content"]
            .as_str()
            .is_some_and(|s| s.contains("ONCE_DECISION"))));
        assert_eq!(selected.len(), 1);
        let receipt = &selected[0]["observer_dispatch"];
        assert_eq!(receipt["provider_call_count"], calls.len());
        assert_eq!(receipt["source"], "external_observer");
        assert_eq!(receipt["discarded_calls"], usize::from(!calls.is_empty()));
        assert_eq!(receipt["provider_first_exact"], false);
        assert!(result
            .messages
            .iter()
            .any(|m| m["tool_call_id"] == receipt["selected_call_id"]
                && m["content"]
                    .as_str()
                    .is_some_and(|s| s.contains("selected_marker"))));
        assert!(!result.messages.iter().any(|m| m["tool_call_id"] == "wrong"));
        assert!(result.messages.iter().any(|m| m["tool_call_id"] == "second"
            && m["content"]
                .as_str()
                .is_some_and(|s| s.contains("other_marker"))));
        assert!(crate::task_origin::provider_messages(&result.messages)
            .iter()
            .all(|m| m.get("observer_dispatch").is_none()));
    }
}

#[tokio::test]
async fn accepted_text_completion_without_tools_cannot_dispatch_or_finalize() {
    let server = MockServer::start();
    let chat = server.mock(|when, then| {
        when.method(POST)
            .path("/chat/completions")
            .body_contains("read_file");
        then.status(400).body("not a chat model");
    });
    let completion = server.mock(|when, then| {
        when.method(POST).path("/completions").matches(|r| {
            serde_json::from_slice::<Value>(r.body.as_deref().unwrap())
                .unwrap()
                .get("tools")
                .is_none()
        });
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(response(ACCEPT, &[read("unoffered", "other.txt")]));
    });
    let dir = tempfile::tempdir().unwrap();
    let start = agent::AgenticStartState {
        messages: vec![json!({"role":"user","content":"Inspect selected.txt."})],
        checkpoint: None,
        cur_cwd: None,
        observation_cache: None,
        session_bridge: None,
        create_checkpoint: false,
    };
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    let cfg = agent::check_catalog_tests::mock_config(&server);
    let result = super::super::scope(
        None,
        Some(offer()),
        Box::pin(agent::run_agentic_json(
            start,
            &cfg,
            dir.path().to_str(),
            2,
            tx,
            None,
            None,
            None,
            true,
            Some(agent::RealizePreset::Off),
            None,
            &crate::approvals::AutoApprover,
        )),
    )
    .await
    .unwrap();
    chat.assert_hits(1);
    completion.assert_hits(1);
    assert!(result.messages.iter().any(|m| m["observer_dispatch_issue"]
        .as_str()
        .is_some_and(|s| s.contains("unavailable"))));
    assert!(!result
        .messages
        .iter()
        .any(|m| m.get("observer_dispatch").is_some()));
    assert!(result
        .messages
        .iter()
        .any(|m| m["tool_call_id"] == "unoffered"
            && m["content"]
                .as_str()
                .is_some_and(|s| s.contains("No tool in this response was executed."))));
    let mut completed = None;
    while let Ok(token) = rx.try_recv() {
        if let crate::streaming::StreamToken::Telemetry(event) = token {
            if event.event == "agent_outcome" {
                completed = event.data["completed"].as_bool();
            }
        }
    }
    assert_eq!(completed, Some(false));
    assert!(crate::task_origin::provider_messages(&result.messages)
        .iter()
        .all(|m| m.get("observer_dispatch_issue").is_none()));
}

#[tokio::test]
async fn diagnostic_observation_uses_only_the_current_native_selection() {
    let quoted = "Quoted example:\n```text\ndecision: accept\n```";
    for (offered, decision, provider_path, actual_path, accepted) in [
        (true, quoted, "other.txt", "other.txt", false),
        (true, quoted, "selected.txt", "selected.txt", false),
        (
            false,
            "decision: accept",
            "selected.txt",
            "selected.txt",
            false,
        ),
        (true, "decision: accept", "other.txt", "selected.txt", true),
        (true, "<observer_response_contract>\ndecision: accept\nreason: Inspect the current selection.\n</observer_response_contract>", "other.txt", "selected.txt", true),
    ] {
        let server = MockServer::start();
        let think = "<think>\ngoal: Inspect both files\nstep: 1\ntool: read_file\nrisk: wrong path\ndoubt: unknown contents\nnext: read the requested file\nverify: inspect its bytes\n</think>";
        let reply = response(
            &format!("{decision}\n\n{think}"),
            &[read("wire", provider_path)],
        );
        server.mock(|when, then| {
            when.method(POST).path("/chat/completions");
            then.status(200)
                .header("content-type", "text/event-stream")
                .body(reply);
        });
        let dir = tempfile::tempdir().unwrap();
        for path in ["selected.txt", "other.txt"] {
            std::fs::write(dir.path().join(path), format!("contents of {path}")).unwrap();
        }
        let start = agent::AgenticStartState {
            messages: vec![
                json!({"role":"user","content":"Inspect both files selected.txt and other.txt."}),
                json!({"role":"assistant","accepted_plan":{"goal":"Inspect both files","steps":["Read the first file","Read the other file"],
                    "acceptance_criteria":["Both files were inspected"],"risks":"wrong path","assumptions":"files exist"}}),
            ],
            checkpoint: None,
            cur_cwd: None,
            observation_cache: None,
            session_bridge: None,
            create_checkpoint: false,
        };
        // Model a pending diagnostic source read, including an unpaired leftover
        // observation, so neither redirection nor receipt stamping can rely on it.
        let args = json!({"path":"selected.txt"});
        let observation = super::super::Observation {
            tool: "read_file",
            arguments: args.clone(),
            wire_arguments: args,
            source_range: true,
        };
        let (tx, mut rx) = tokio::sync::mpsc::channel(512);
        let cfg = agent::check_catalog_tests::mock_config(&server);
        let result = super::super::scope(
            Some(observation),
            offered.then(offer),
            Box::pin(agent::run_agentic_json(
                start,
                &cfg,
                dir.path().to_str(),
                1,
                tx,
                None,
                None,
                None,
                true,
                Some(agent::RealizePreset::Off),
                None,
                &crate::approvals::AutoApprover,
            )),
        )
        .await
        .unwrap();
        let mut recorded = vec![];
        while let Ok(token) = rx.try_recv() {
            if let crate::streaming::StreamToken::Telemetry(event) = token {
                if event.event == "coder_response_decision" {
                    recorded.push(event.data["decision"].clone());
                }
            }
        }
        assert_eq!(recorded, if accepted { vec![json!("accept")] } else { vec![] });
        let tool = result
            .messages
            .iter()
            .find(|m| m["role"] == "tool")
            .expect("native read result");
        assert!(
            tool["content"]
                .as_str()
                .unwrap()
                .contains(&format!("contents of {actual_path}")),
            "{tool}"
        );
        assert_eq!(super::super::accepted_read_result(tool), accepted);
        assert_eq!(
            result
                .messages
                .iter()
                .any(|m| m.get("observer_dispatch").is_some()),
            accepted
        );
    }
}

#[tokio::test]
async fn impact_refusal_retains_the_selected_call_without_stamping_a_reused_id() {
    let server = MockServer::start();
    let first = server.mock(|when, then| {
        when.method(POST).path("/chat/completions").matches(|request| {
            !String::from_utf8_lossy(request.body.as_deref().unwrap_or_default())
                .contains(super::super::EARLY_GATE_REFUSAL)
        });
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(response(
                &format!("{ACCEPT}\n<impact>\nchanged: wrote notes\nprogress: step 99\nremaining_gap: read selected.txt\n</impact>"),
                &[read("reused", "selected.txt")],
            ));
    });
    let retry = server.mock(|when, then| {
        when.method(POST)
            .path("/chat/completions")
            .body_contains(super::super::EARLY_GATE_REFUSAL);
        then.status(200)
            .header("content-type", "text/event-stream")
            .body(response(
                "<impact>\nchanged: wrote notes\nprogress: step 2\nremaining_gap: read other.txt\n</impact>\n<think>\ngoal: Inspect both files\nstep: 2\ntool: read_file\nrisk: wrong path\ndoubt: unknown contents\nnext: read other.txt\nverify: inspect its bytes\n</think>",
                &[read("reused", "other.txt")],
            ));
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("selected.txt"), "selected_marker").unwrap();
    std::fs::write(dir.path().join("other.txt"), "other_marker").unwrap();
    let root = "Inspect both files selected.txt and other.txt.";
    let start = agent::AgenticStartState {
        messages: vec![
            json!({"role":"user","content":root}),
            json!({"role":"assistant","accepted_plan":{"goal":"Inspect both files","steps":["Read selected.txt","Read other.txt"],
                "acceptance_criteria":["Both files were inspected"],"risks":"wrong path","assumptions":"files exist"},
                "tool_calls":[{"id":"prior-write","type":"function","function":{"name":"write_file","arguments":r#"{"path":"notes.txt","content":"notes"}"#}}]}),
            json!({"role":"tool","tool_call_id":"prior-write","content":"OK: wrote 'notes.txt'"}),
        ],
        checkpoint: None,
        cur_cwd: None,
        observation_cache: None,
        session_bridge: None,
        create_checkpoint: false,
    };
    let (tx, _rx) = tokio::sync::mpsc::channel(512);
    let cfg = agent::check_catalog_tests::mock_config(&server);
    let budget = crate::work_budget::WorkBudget::new(root, 3, None);
    let result = crate::work_budget::scope(
        Some(crate::work_budget::Context {
            budget: budget.clone(),
            role: "coder",
        }),
        super::super::scope(
            None,
            Some(offer()),
            Box::pin(agent::run_agentic_json(
                start,
                &cfg,
                dir.path().to_str(),
                2,
                tx,
                None,
                None,
                None,
                true,
                Some(agent::RealizePreset::Off),
                None,
                &crate::approvals::AutoApprover,
            )),
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        (first.hits(), retry.hits()),
        (1, 1),
        "{:?}",
        result.messages
    );
    let calls: Vec<_> = result
        .messages
        .iter()
        .filter(|m| m["tool_calls"][0]["id"] == "reused")
        .collect();
    let [selected, retried] = calls.as_slice() else {
        panic!("Missing selected and retried rows: {:?}", result.messages);
    };
    assert_eq!(selected["observer_dispatch"]["selected_call_id"], "reused");
    assert_eq!(
        selected["tool_calls"][0],
        read("reused", "selected.txt").to_json()
    );
    assert!(selected["content"].as_str().unwrap().is_empty());
    assert!(retried.get("observer_dispatch").is_none());
    assert_eq!(
        retried["tool_calls"][0],
        read("reused", "other.txt").to_json()
    );
    let results: Vec<_> = result
        .messages
        .iter()
        .filter(|m| m["tool_call_id"] == "reused")
        .collect();
    let [refusal, executed] = results.as_slice() else {
        panic!(
            "Missing selected refusal and retry result: {:?}",
            result.messages
        );
    };
    assert!(refusal["content"]
        .as_str()
        .unwrap()
        .starts_with("GOVERNOR BLOCKED"));
    assert!(executed["content"]
        .as_str()
        .unwrap()
        .contains("other_marker"));
    assert_eq!(
        agent::governor_signals::governor_block_iter_relief(&result.messages),
        0
    );
    let state = budget.snapshot();
    assert_eq!(state.requests.len(), 2);
    assert_eq!(state.task_requests(), 2);
}

#[tokio::test]
async fn stamp_is_consumed_at_the_turn_boundary_and_requires_the_selected_tool() {
    super::super::scope(None, None, async {
        let receipt = || TranscriptReceipt {
            start: 0,
            data: json!({"selected_call_id":"reused","selected_tool":"read_file"}),
        };
        let row = |call: ToolCallData| json!({"role":"assistant","tool_calls":[call.to_json()]});
        let selected = row(read("reused", "selected.txt"));

        let mut history = vec![];
        super::super::record_selection(receipt());
        super::super::stamp_selection(&mut history);
        history.push(selected.clone());
        super::super::stamp_selection(&mut history);
        assert!(history[0].get("observer_dispatch").is_none());

        let wrong_tool = ToolCallData {
            name: "list_dir".into(),
            ..read("reused", "selected.txt")
        };
        let mut same_turn = vec![row(wrong_tool), selected];
        super::super::record_selection(receipt());
        super::super::stamp_selection(&mut same_turn);
        assert!(same_turn
            .iter()
            .all(|m| m.get("observer_dispatch").is_none()));
    })
    .await;
}
