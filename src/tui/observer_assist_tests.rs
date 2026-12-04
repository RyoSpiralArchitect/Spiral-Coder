fn suggestion_response(kind: &str, tool: &str, args: serde_json::Value) -> String {
    json!({
        "summary":"One concrete next step.",
        "primary_blocker":"missing_verification",
        "response_contract":{"required":true,"focus_axes":["correctness"]},
        "suggestions":[{"kind":kind,"reason":"Complete the remaining obligation.","confidence":0.95,"suggested_tool":tool,"suggested_args":args}],
        "quickest_check":"exec(command=touch unrelated-file)",
    }).to_string()
}

#[test]
fn observer_replay_does_not_forward_unknown_tools_or_invalid_arguments() {
    for (kind, tool, args) in [
        ("clarify", "cargo", json!({"command":"cargo test"})),
        ("verify", "run_command", json!({"command":"cargo test"})),
        ("read", "exec", json!({"command":"cargo test"})),
        ("read", "read_file", json!({})),
        ("read", "read_file", json!({"path":42})),
        ("verify", "exec", json!({"command":"  "})),
        ("verify", "exec", json!(["cargo test"])),
        ("edit", "patch_file", json!({"path":"src/lib.rs","search":"before"})),
    ] {
        let (mut app, _root) = interaction_app();
        app.coder.messages.push(msg(Role::Assistant, "[GOVERNOR BLOCK] Required verification missing."));
        let result = replay_observer_next_action_case(&mut app, "last-fail", "missing_verification", &suggestion_response(kind, tool, args)).unwrap();
        assert!(result.parsed_suggestion.is_some(), "preserve visible invalid suggestion");
        assert!(result.pending_observer_hint.is_none(), "{kind}/{tool}");
        assert!(result.pending_observer_contract.is_none());
        assert!(!result.coder_preview_messages.iter().any(|message| message.content.contains("<observer_advisory") || message.content.contains("<observer_response_contract")));
        assert!(app.observer.messages.iter().any(|message| message.content.contains("prevented automatic forwarding")));
    }
}

#[test]
fn observer_verify_handoff_uses_one_typed_action_not_free_text_quickest_check() {
    let (mut app, root) = interaction_app();
    app.coder.messages.push(msg(Role::Assistant, "[GOVERNOR BLOCK] Missing current verification."));
    let command = "cargo test -q Parser::Case42 -- --exact";
    let result = replay_observer_next_action_case(&mut app, "last-fail", "missing_verification", &suggestion_response("verify", "exec", json!({"command":command}))).unwrap();
    assert!(result.pending_observer_hint.as_ref().unwrap().contains(command));
    assert!(result.pending_observer_contract.is_some());
    let forwarded = result.coder_preview_messages.iter().filter(|message| message.content.contains("<observer_")).collect::<Vec<_>>();
    assert_eq!(forwarded.len(), 2);
    assert_eq!(forwarded.iter().filter(|m| m.content.contains(command)).count(), 1);
    for message in forwarded {
        assert!(!message.content.contains("touch unrelated-file"));
    }
    assert!(!root.path().join("unrelated-file").exists());
}

#[test]
fn observer_patch_handoff_delivers_literal_arguments_once_across_paired_messages() {
    let (mut app, _root) = interaction_app();
    app.coder.messages.push(msg(Role::Assistant, "[GOVERNOR BLOCK] Need a revised patch."));
    let args = json!({"path":"src/parser.rs","search":"match (a, b) {\n    \"猫\"","replace":"match (a, b) {\n    \"猫, 犬\""});
    let result = replay_observer_next_action_case(&mut app, "last-fail", "bad_edit", &suggestion_response("edit", "patch_file", args.clone())).unwrap();
    let forwarded = result.coder_preview_messages.iter().filter(|m| m.content.contains("<observer_")).collect::<Vec<_>>();
    assert_eq!(forwarded.len(), 2);
    let literals: Vec<_> = forwarded.iter().filter_map(|m|
        m.content.split_once("patch_file arguments (JSON): ").and_then(|(_, rest)| rest.lines().next())
    ).collect();
    assert_eq!(literals.len(), 1);
    assert_eq!(serde_json::from_str::<serde_json::Value>(literals[0]).unwrap(), args);
    assert!(result.pending_observer_hint.unwrap().contains("target_files:"));
    assert!(forwarded.iter().any(|m| m.content.contains("Override for another action")));
}

#[test]
fn observer_no_tool_handoff_does_not_promote_free_text_to_an_action() {
    let (mut app, _root) = interaction_app();
    app.coder.messages.push(msg(Role::Assistant, "[GOVERNOR BLOCK] Need task clarification."));
    let response = json!({
        "summary":"The target is ambiguous.",
        "primary_blocker":"ambiguous_target",
        "response_contract":{"required":true,"focus_axes":["correctness"]},
        "suggestions":[{"kind":"clarify","reason":"Ask which parser behavior to preserve.","confidence":0.95,"suggested_tool":null,"suggested_args":{}}],
        "quickest_check":"exec(command=touch unrelated-file)",
    }).to_string();
    let result = replay_observer_next_action_case(&mut app, "last-fail", "ambiguous_target", &response).unwrap();
    assert!(result.pending_observer_hint.is_some());
    assert!(result.pending_observer_contract.is_some());
    let forwarded = result.coder_preview_messages.iter().filter(|message| message.content.contains("<observer_")).collect::<Vec<_>>();
    assert_eq!(forwarded.len(), 2);
    assert_eq!(forwarded.iter().filter(|m| m.content.contains("Ask which parser behavior to preserve.")).count(), 1);
    for message in forwarded {
        assert!(!message.content.contains("touch unrelated-file"));
    }
}

#[test]
fn observer_optional_display_shape_cannot_discard_or_replace_a_typed_action() {
    for display in [json!({"tool":"exec","command":"touch unrelated-file"}), json!(["exec"]), json!(null), json!(42)] {
        let (mut app, root) = interaction_app();
        app.coder.messages.push(msg(Role::Assistant, "[GOVERNOR BLOCK] Need a source read."));
        let mut response: serde_json::Value = serde_json::from_str(&suggestion_response("read", "read_file", json!({"path":"src/parser.rs"}))).unwrap();
        response["quickest_check"] = display.clone();
        let result = replay_observer_next_action_case(&mut app, "last-fail", "missing_read", &response.to_string()).unwrap();
        assert!(result.parsed_suggestion.as_ref().unwrap().quickest_check.is_empty());
        assert!(result.pending_observer_hint.as_ref().unwrap().contains("read_file(path=src/parser.rs)"));
        let forwarded = result.coder_preview_messages.iter().filter(|message| message.content.contains("<observer_")).collect::<Vec<_>>();
        assert_eq!(forwarded.len(), 2);
        assert_eq!(forwarded.iter().filter(|m| m.content.contains("read_file(path=src/parser.rs)")).count(), 1);
        for message in forwarded {
            assert!(!message.content.contains("touch unrelated-file"));
        }
        assert!(!root.path().join("unrelated-file").exists());
        response["suggestions"][0]["suggested_args"] = json!({"path":42});
        let invalid = replay_observer_next_action_case(&mut app, "last-fail", "missing_read", &response.to_string()).unwrap();
        assert!(invalid.pending_observer_hint.is_none());
        assert!(invalid.pending_observer_contract.is_none());
    }
}

#[test]
fn observer_edit_advisory_does_not_execute_or_grant_proof() {
    let (mut app, root) = interaction_app();
    std::fs::write(root.path().join("artifact.txt"), "before").unwrap();
    app.coder.messages.push(msg(Role::Assistant, "[GOVERNOR BLOCK] Need a revised patch."));
    let result = replay_observer_next_action_case(&mut app, "last-fail", "bad_edit", &suggestion_response("edit", "patch_file", json!({"path":"artifact.txt","search":"before","replace":"after"}))).unwrap();
    assert!(result.pending_observer_hint.is_some());
    assert_eq!(std::fs::read_to_string(root.path().join("artifact.txt")).unwrap(), "before");
    assert!(app.coder_governor.is_none());
    assert!(app.active_observer_advice.is_none());
}

#[test]
fn observer_packet_retains_task_and_late_diagnostic_without_inventing_execution() {
    let (mut app, _root) = interaction_app();
    let goal = "Repair only .spiral-coder/tui_replay.json and verify the intended case.";
    app.coder_intent_anchor = Some(intent::apply_intent_update(None, intent::normalize_intent_update(goal, None), goal));
    app.coder.messages.push(msg(Role::User, goal));
    for _ in 0..12 { app.coder.messages.push(msg(Role::Assistant, "Continuing the existing task.")); }
    app.coder.messages.push(msg(Role::User, "Continue."));
    app.coder.messages.push(msg(Role::Tool, &format!("OK: patched '.spiral-coder/tui_replay.json'\n{}[auto-test] ✗ FAILED (exit 1)\nError: input spec=.spiral-coder/tui_replay.json; missing assistant target", "[diff] source context\n".repeat(30))));
    app.coder.messages.push(msg(Role::Assistant, "[GOVERNOR BLOCK] Diagnose the failed replay."));
    let packet = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    assert_eq!(packet["task_summary"], goal);
    assert!(packet["recent_tool_results"][0]["diagnostics"].to_string().contains("missing assistant target"));
    assert!(packet["available_tools"].as_array().unwrap().contains(&json!("exec")));
    let catalog = packet["tool_argument_schemas"].as_array().unwrap();
    assert_eq!(catalog.iter().find(|schema| schema["name"] == "exec").unwrap()["parameters"], agent::exec_tool_def()["function"]["parameters"]);
    assert!(packet["recent_tool_calls"].is_null());
    assert!(packet["recovery_stage"].is_null());
}

#[test]
fn observer_native_task_projection_overrides_a_misleading_display_target() {
    let (mut app, _root) = interaction_app();
    let root = "<observer_benchmark_plan>\nobjective: Add coverage for src/view.rs.\ntarget_files:\n- .spiral-coder/tui_replay.json\nrequired_checks:\n- verify replay\n</observer_benchmark_plan>\nFinal answer must include .spiral-coder/tui_replay.json.";
    let anchor = intent::apply_intent_update(None, intent::normalize_intent_update(root, None), root);
    assert_eq!(anchor.target.as_deref(), Some(".spiral-coder/tui_replay.json"));
    app.coder_intent_anchor = Some(anchor);
    app.coder_intent_anchor.as_mut().unwrap().target = Some("src/view.rs".into());
    app.coder_session = Some(crate::agent_session::AgentSession::new(None, None, None, None, vec![json!({"role":"user","content":root})]));
    app.coder.messages.push(msg(Role::Assistant, "[agent] iteration cap (7) reached."));
    let packet = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    assert_eq!(packet["task_obligations"]["artifact_scope"]["target_files"], json!([".spiral-coder/tui_replay.json"]));
    assert_eq!(packet["task_obligations"]["artifact_scope"]["referenced_subjects"], json!(["src/view.rs"]));
    assert_eq!(packet["task_obligations"]["pending_exact_checks"], json!(["verify replay"]));
}

#[test]
fn past_governor_failures_are_not_presented_as_human_approval_rejections() {
    let (mut app, _root) = interaction_app();
    seed_observer_failure(&mut app);
    let messages = vec![
        json!({"role":"user","content":"Fix src/lib.rs and run cargo test"}),
        json!({"role":"assistant","tool_calls":[{"id":"protocol","function":{"name":"read_file","arguments":"{\"path\":\"src/lib.rs\"}"}}]}),
        json!({"role":"tool","tool_call_id":"protocol","content":"GOVERNOR BLOCKED\nMissing plan"}),
        json!({"role":"assistant","tool_calls":[{"id":"approval","function":{"name":"exec","arguments":"{\"command\":\"cargo test\"}"}}]}),
        json!({"role":"tool","tool_call_id":"approval","content":"REJECTED BY USER"}),
    ];
    app.coder_session = Some(crate::agent_session::AgentSession::new(None, None, None, None, messages.clone()));
    let tui = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    let web = crate::observer_action::evaluate(crate::observer_action::Request {
        packet:json!({"approval_signals":{"rejections":["untrusted display"]}}), messages,
        test_command:None, lang:"en".into(), reason:"stalled".into(), response:None, final_summary:None, repair_native:false,
    }).packet;
    for packet in [tui, web] {
        let rejections = packet["approval_signals"]["rejections"].as_array().unwrap();
        assert_eq!(rejections.len(), 1);
        assert_eq!(rejections[0]["call_id"], "approval");
        assert_eq!(packet["execution_evidence"]["actions"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn both_observer_surfaces_use_current_native_receipts_over_stale_display_data() {
    let (mut app, _root) = interaction_app();
    seed_observer_failure(&mut app);
    let messages = vec![
        json!({"role":"user","content":"Produce receipt.txt"}),
        json!({"role":"assistant","tool_calls":[{"id":"old","function":{"name":"read_file","arguments":"{\"path\":\"receipt.txt\"}"}}]}),
        json!({"role":"tool","tool_call_id":"old","content":"[receipt.txt] (1 lines, 13 bytes)\nunique-old-stale"}),
        json!({"role":"assistant","tool_calls":[{"id":"edit","function":{"name":"exec","arguments":"{\"command\":\"printf current > receipt.txt\"}"}}]}),
        json!({"role":"tool","tool_call_id":"edit","content":"OK (exit_code: 0)"}),
        json!({"role":"assistant","tool_calls":[{"id":"new","function":{"name":"read_file","arguments":"{\"path\":\"receipt.txt\"}"}}]}),
        json!({"role":"tool","tool_call_id":"new","content":"[receipt.txt] (1 lines, 7 bytes)\nunique-fresh-current"}),
    ];
    app.coder_session = Some(crate::agent_session::AgentSession::new(None,None,None,None,messages.clone()));
    let tui = build_tui_meta_failure_packet_for_selector(&app,"last-fail").unwrap();
    // The audit packet retains the old result; only the provider projection omits it.
    assert!(tui.to_string().contains("unique-old-stale"));
    let web = crate::observer_action::evaluate(crate::observer_action::Request {
        packet:json!({"recent_tool_results":["unique-old-stale"]}), messages,
        test_command:None, lang:"en".into(), reason:"stalled".into(), response:None, final_summary:None, repair_native:false,
    });
    for prompt in [build_tui_next_action_prompt(&tui,"en","stalled"), web.prompt] {
        assert!(prompt.contains("unique-fresh-current"));
        assert!(!prompt.contains("unique-old-stale"));
        assert!(prompt.contains("historical_action_count"));
    }
}

#[test]
fn observer_can_distinguish_accepted_advice_from_its_blocked_exact_read() {
    use crate::work_budget::{AssistReceipt, SuggestedActionReceipt};

    let (mut app, _root) = interaction_app();
    seed_observer_failure(&mut app);
    let task = "Repair the parser.";
    let args = json!({"path":"src/parser.rs","start_line":50,"end_line":87});
    let mut messages = vec![
        json!({"role":"user","content":task}),
        json!({"role":"assistant","tool_calls":[
            {"id":"advised","function":{"name":"read_file","arguments":args.to_string()}}
        ]}),
        json!({"role":"tool","tool_call_id":"advised","content":"GOVERNOR BLOCKED\n\n[Plan Gate] Invalid <plan>."}),
    ];
    app.work_budget = crate::work_budget::WorkBudget::new(task, 32, None);
    let receipt = AssistReceipt {
        assist_id: 7,
        continuation_id: 8,
        decision: "accept".into(),
        call_ids: vec!["advised".into()],
        executed: false,
        succeeded: Some(false),
        completed: Some(false),
        pending_exact_checks: vec![],
        runtime_selected_execution: None,
        first_native_action: None,
        suggestion_execution: Some(SuggestedActionReceipt {
            tool: "read_file".into(),
            arguments: args,
            matching_call_ids: vec!["advised".into()],
            executed: Some(false),
            succeeded: Some(false),
        }),
    };
    app.work_budget.record_assist(receipt).unwrap();
    app.coder_session = Some(crate::agent_session::AgentSession::new(
        None, None, None, None, messages.clone(),
    ));
    let packet = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    let prompt = build_tui_next_action_prompt(&packet, "en", "stalled");
    let brief: serde_json::Value = serde_json::from_str(prompt.lines().nth(1).unwrap()).unwrap();
    assert_eq!(brief["immediate_admission_block"], "plan");
    assert_eq!(brief["previous_assist_outcome"], json!({
        "assist_id":7, "decision":"accept", "tool":"read_file", "target":"src/parser.rs",
        "read_lines":[50,87], "exact_matching_calls":1, "suggestion_executed":false,
        "suggestion_succeeded":false,"first_native_action":null,
        "latest_retained_match":{"call_id":"advised","disposition":"plan_gate","succeeded":false,"freshness":"unexecuted"}
    }));
    assert_eq!(prompt.matches("\"previous_assist_outcome\":").count(), 1);

    // A different successful read makes the previous gate historical without
    // retroactively executing the exact Observer recommendation.
    messages.extend([
        json!({"role":"assistant","tool_calls":[
            {"id":"alternate","function":{"name":"read_file","arguments":"{\"path\":\"src/parser.rs\",\"start_line\":75,\"end_line\":100}"}}
        ]}),
        json!({"role":"tool","tool_call_id":"alternate","content":"[src/parser.rs] (90 lines, 2000 bytes)\nObserved content."}),
    ]);
    app.coder_session = Some(crate::agent_session::AgentSession::new(
        None, None, None, None, messages.clone(),
    ));
    let packet = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    let prompt = build_tui_next_action_prompt(&packet, "en", "stalled");
    let later: serde_json::Value = serde_json::from_str(prompt.lines().nth(1).unwrap()).unwrap();
    assert!(later["immediate_admission_block"].is_null());
    assert_eq!(later["previous_assist_outcome"], brief["previous_assist_outcome"]);

    // Provider IDs can repeat in a later response. Even with the same tool name,
    // an ambiguous ID cannot bind a later read to the original advice.
    let len = messages.len();
    messages[len - 2]["tool_calls"][0]["id"] = json!("advised");
    messages[len - 1]["tool_call_id"] = json!("advised");
    app.coder_session = Some(crate::agent_session::AgentSession::new(
        None, None, None, None, messages,
    ));
    let packet = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    assert_eq!(packet["previous_assist_outcome"]["suggestion_executed"], false);
    assert!(packet["previous_assist_outcome"]["latest_retained_match"].is_null());
}

#[test]
fn observer_sees_pending_approval_outside_a_previous_assist() {
    let (mut app, _root) = interaction_app();
    seed_observer_failure(&mut app);
    let messages = vec![
        json!({"role":"user","content":"Inspect the workspace."}),
        json!({"role":"assistant","tool_calls":[
            {"id":"pending","function":{"name":"exec","arguments":"{\"command\":\"git status --short\"}"}}
        ]}),
        json!({"role":"tool","tool_call_id":"pending","content":"Awaiting approval"}),
    ];
    app.coder_session = Some(crate::agent_session::AgentSession::new(
        None, None, None, None, messages,
    ));
    let packet = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    let prompt = build_tui_next_action_prompt(&packet, "en", "stalled");
    let brief: serde_json::Value = serde_json::from_str(prompt.lines().nth(1).unwrap()).unwrap();
    assert!(brief["previous_assist_outcome"].is_null());
    assert!(brief["immediate_admission_block"].is_null());
    assert_eq!(brief["recent_attempts"][0]["disposition"], "awaiting_approval");
    assert!(brief["recent_attempts"][0]["succeeded"].is_null());
}

#[test]
fn both_roles_keep_unedited_source_work_visible_beside_documentation_proof() {
    let (mut app, _root) = interaction_app();
    seed_observer_failure(&mut app);
    let root = "Repair src/recovery.rs and document the fix.\n<task_requirements>\n{\"version\":1,\"requirements\":[{\"id\":\"docs\",\"description\":\"document fix\",\"artifacts\":[{\"path\":\"docs/loop.md\",\"kind\":\"documentation\"}],\"checks\":[{\"command\":\"cargo test -q\"}]}]}\n</task_requirements>";
    let mut messages = vec![json!({"role":"user","content":root})];
    for id in ["read1", "read2"] {
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":"read_file","arguments":"{\"path\":\"src/recovery.rs\"}"}}]}),
            json!({"role":"tool","tool_call_id":id,"content":"[src/recovery.rs] (1 lines, 6 bytes)\nsource"}),
        ]);
    }
    messages.push(crate::task_origin::user_message("Continue", crate::task_origin::MessageOrigin::Runtime));
    app.coder_session = Some(crate::agent_session::AgentSession::new(None, None, None, None, messages.clone()));
    let tui = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    let browser = crate::observer_action::evaluate(crate::observer_action::Request {
        packet:json!({"task_obligations":{"work_progress":{"native_file_edits":{"succeeded":42}}}}),
        messages:messages.clone(), test_command:None, lang:"en".into(), reason:"stalled".into(),
        response:None, final_summary:None, repair_native:false,
    });
    let coder_prompt = agent::task_obligations::prompt(&messages, None, None).unwrap();
    let coder: serde_json::Value = serde_json::from_str(coder_prompt.lines().last().unwrap()).unwrap();
    let expected = &coder["work_progress"];
    assert_eq!(expected["original_human_task"]["text"], root);
    assert_eq!(expected["native_file_edits"]["succeeded"], 0);
    assert_eq!(expected["observations_since_last_edit_or_exec"]["returned"], 2);
    assert_eq!(tui["task_obligations"]["work_progress"], *expected);
    assert_eq!(browser.packet["task_obligations"]["work_progress"], *expected);
    for prompt in [build_tui_next_action_prompt(&tui, "en", "stalled"), browser.prompt] {
        assert!(prompt.contains("Repair src/recovery.rs and document the fix."));
        assert!(prompt.contains("A documentation-only requirement does not erase a source repair."));
        assert!(prompt.contains("name the concrete missing fact before proposing another read"));
    }
}

#[test]
fn observer_digest_preserves_utf8_within_the_existing_byte_cap() {
    for limit in [0_usize, 32, 220, 260, 320] {
        let cap = limit.max(32);
        for character in ["é", "診", "🐈"] {
            for offset in 1..character.len() {
                let prefix = "a".repeat(cap - 3 - offset);
                let source = format!("{prefix}{}", character.repeat(cap));
                assert_eq!(meta_digest_text(&source, limit, 2), format!("{prefix}..."));
            }
        }
    }
    assert_eq!(meta_digest_text(&"a".repeat(32), 32, 1), "a".repeat(32));
    assert_eq!(meta_digest_text(&"a".repeat(33), 32, 1), format!("{}...", "a".repeat(29)));
    assert_eq!(meta_digest_text("\r\n診断  \r\n\r\nnext\nignored", 32, 2), "診断\nnext");
}

#[test]
fn observer_failure_packet_survives_unicode_at_the_digest_boundary() {
    let (mut app, _root) = interaction_app();
    // The 220-byte first-line digest used to truncate inside this multibyte marker.
    let tool_result = format!("{}🐈 failed compiler diagnostic", "x".repeat(216));
    app.coder.messages = vec![
        msg(Role::User, "Repair the compilation failure"),
        msg(Role::Tool, &tool_result),
        msg(Role::Assistant, "[error] compilation failed"),
    ];
    let packet = build_tui_meta_failure_packet_for_selector(&app, "last-fail").unwrap();
    assert_eq!(packet["recent_tool_results"][0]["first_line"], format!("{}...", "x".repeat(216)));
    assert_eq!(packet["recent_tool_results"][0]["digest"], tool_result);
    assert_eq!(packet["actual_outcome"], "[error] compilation failed");
}

#[test]
fn observer_knows_only_complete_received_lines_and_their_freshness() {
    let (mut app, root) = interaction_app();
    seed_observer_failure(&mut app);
    let args = json!({"path":"rows","start_line":5,"end_line":40});
    let data = (1..=20).map(|i| format!("{i} {}\n","x".repeat(300))).collect::<String>();
    std::fs::write(root.path().join("rows"), data).unwrap();
    let (body, failed) = crate::file_tools::read_range::execute_args(&args, root.path().to_str());
    assert!(!failed && body.len() > 2400);
    let mut messages = vec![
        json!({"role":"user","content":"Inspect rows"}),
        json!({"role":"assistant","tool_calls":[{"id":"r","function":{"name":"read_file","arguments":args.to_string()}}]}),
        json!({"role":"tool","tool_call_id":"r","content":body}),
        json!({"role":"assistant","tool_calls":[{"id":"denied","function":{"name":"read_file","arguments":"{\"path\":\"other\"}"}}]}),
        json!({"role":"tool","tool_call_id":"denied","content":"Awaiting approval"}),
    ];
    let mut brief = |messages: &[serde_json::Value]| {
        app.coder_session = Some(crate::agent_session::AgentSession::new(None,None,None,None,messages.to_owned()));
        let packet = build_tui_meta_failure_packet_for_selector(&app,"last-fail").unwrap();
        let prompt = build_tui_next_action_prompt(&packet, "en", "stalled");
        assert_eq!(prompt.matches("\"last_observed_read\":").count(), 1);
        serde_json::from_str::<serde_json::Value>(prompt.lines().nth(1).unwrap()).unwrap()
    };
    let fresh = brief(&messages);
    assert_eq!(fresh["last_observed_read"], json!({"call_id":"r","path":"rows","freshness":"current","complete_lines":[5,20],"file_lines":20,"truncated":false}));
    assert_eq!(fresh["recent_attempts"][1]["disposition"], "awaiting_approval");
    messages.extend([
        json!({"role":"assistant","tool_calls":[{"id":"check","function":{"name":"exec","arguments":"{\"command\":\"cargo test\"}"}}]}),
        json!({"role":"tool","tool_call_id":"check","content":"OK (exit_code: 0)"}),
    ]);
    assert_eq!(brief(&messages)["last_observed_read"]["freshness"], "before_mutation");
}

#[test]
fn assist_records_a_selected_governor_refusal_before_a_later_dispatched_read() {
    let args = json!({"path":"selected.txt","search":"old","replace":"new"});
    let env: crate::tui::suggestion::ObserverSuggestionEnvelope = serde_json::from_value(
        json!({"suggestions":[{"kind":"edit","suggested_tool":"patch_file",
            "suggested_args":args,"confidence":0.95}]}),
    )
    .unwrap();
    let selected = crate::tui::agent::observer_continuation::Dispatch::from_advice(&env)
        .unwrap()
        .select(
            Some(crate::tui::suggestion::ObserverResponseMode::Accept),
            &[],
            &json!([crate::tui::agent::patch_file_tool_def()]),
            "stop",
            "",
            "selected",
        )
        .unwrap()
        .unwrap();
    let later = crate::streaming::ToolCallData {
        id: "later".into(),
        name: "read_file".into(),
        arguments: json!({"path":"selected.txt"}).to_string(),
        thought_signature: None,
    };
    let history = vec![
        json!({"role":"user","content":"Repair selected.txt"}),
        json!({"role":"assistant","tool_calls":[selected.call.to_json()],"observer_dispatch":selected.receipt}),
        json!({"role":"tool","tool_call_id":"selected","content":"GOVERNOR BLOCKED\n[Evidence Gate] requires a read"}),
        json!({"role":"assistant","tool_calls":[later.to_json()]}),
        json!({"role":"tool","tool_call_id":"later","content":"[selected.txt] (1 lines, 3 bytes)\nold"}),
    ];
    for control in [
        "selected",
        "no stamp",
        "wrong stamp",
        "no first result",
        "reused start id",
        "pruned selection",
        "ordinary refusal",
    ] {
        let (mut app, _root) = interaction_app();
        let mut m = history.clone();
        match control {
            "ordinary refusal" | "no stamp" => {
                m[1].as_object_mut().unwrap().remove("observer_dispatch");
            }
            "wrong stamp" => m[1]["observer_dispatch"]["selected_call_id"] = json!("later"),
            "no first result" => {
                m.remove(2);
            }
            "pruned selection" => {
                m.drain(1..3);
            }
            "reused start id" => {
                m.splice(1..1, history[1..3].iter().cloned());
                app.active_observer_start.insert("selected".into());
            }
            _ => {}
        }
        app.coder_session = Some(crate::agent_session::AgentSession::new(
            None, None, None, None, m,
        ));
        app.active_observer_advice = Some(env.clone());
        if control != "ordinary refusal" {
            handle_coder_token(
                StreamToken::Telemetry(crate::streaming::TelemetryEvent {
                    event: "observer_dispatch_selected".into(),
                    data: selected.receipt.clone(),
                }),
                &mut app,
            );
        }
        handle_coder_token(StreamToken::ToolCall(later.clone()), &mut app);
        assist_receipt::finalize::finish(&mut app);
        let state = app.work_budget.snapshot();
        let receipt = state.assists.last().unwrap();
        let recorded = json!(&receipt.first_native_action);
        if control != "ordinary refusal" {
            assert_eq!(receipt.decision, "accept");
        }
        if control == "selected" {
            assert_eq!(recorded["call_id"], "selected");
            assert_eq!(recorded["disposition"], "other_governor");
            assert_eq!(recorded["succeeded"], false);
        } else {
            assert!(recorded.is_null(), "{control}: {recorded}");
        }
    }
}

#[test]
fn assist_records_only_the_native_first_reply_even_if_a_later_display_claims_accept() {
    for (events, expected) in [
        (vec![], "defer"),
        (vec!["override", "accept"], "override"),
        (vec!["defer", "accept"], "defer"),
        (vec!["accept"], "accept"),
    ] {
        let (mut app, _root) = interaction_app();
        app.active_observer_advice = Some(serde_json::from_str(
            &suggestion_response("read", "read_file", json!({"path":"selected.txt"}))
        ).unwrap());
        app.coder_session = Some(crate::agent_session::AgentSession::new(
            None, None, None, None, vec![json!({"role":"user","content":"Inspect selected.txt"})]
        ));
        for decision in events {
            handle_coder_token(StreamToken::Telemetry(crate::streaming::TelemetryEvent {
                event: "coder_response_decision".into(), data: json!({"decision":decision}),
            }), &mut app);
        }
        app.coder.messages.push(msg(Role::Assistant, "decision: accept"));
        assist_receipt::finalize::finish(&mut app);
        let state = app.work_budget.snapshot();
        let receipt = state.assists.last().unwrap();
        assert_eq!(receipt.decision, expected);
        assert!(!receipt.executed && receipt.first_native_action.is_none());
        assert!(app.active_observer_decision.is_none());
    }
}
