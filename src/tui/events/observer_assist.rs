use super::*;

pub(super) fn build_tui_meta_failure_packet_for_selector(
    app: &App,
    selector: &str,
) -> Result<serde_json::Value, String> {
    let target_idx = resolve_assist_target(
        &app.coder.messages,
        app.coder_completed,
        app.coder.streaming,
        selector,
    )?;
    let Some(target_msg) = app.coder.messages.get(target_idx) else {
        return Err(format!(
            "meta-diagnose: no coder message found for `coder-{target_idx}`"
        ));
    };
    let start = target_idx.saturating_sub(8);
    let base = &app.coder.messages[start..=target_idx];
    let recent_users: Vec<String> = base
        .iter()
        .filter(|m| matches!(m.role, Role::User) && m.complete)
        .rev()
        .take(3)
        .map(|m| meta_digest_text(&m.content, 220, 4))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let recent_assistant: Vec<String> = base
        .iter()
        .enumerate()
        .filter(|(i, m)| {
            *i + start != target_idx && matches!(m.role, Role::Assistant) && m.complete
        })
        .rev()
        .take(3)
        .map(|(_, m)| meta_digest_text(&m.content, 220, 4))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let recent_tool_results: Vec<serde_json::Value> = base
        .iter()
        .filter(|m| matches!(m.role, Role::Tool) && m.complete)
        .rev()
        .take(4)
        .map(|m| {
            json!({
                "digest": meta_digest_text(&m.content, 260, 6),
                "first_line": meta_first_line(&m.content, 220),
                "diagnostics": diagnostic_lines(&m.content),
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let intent_anchor = app
        .coder_intent_anchor
        .as_ref()
        .map(|anchor| {
            json!({
                "revision": anchor.revision,
                "goal": anchor.goal,
                "target": anchor.target,
                "constraints": anchor.constraints,
                "success_criteria": anchor.success_criteria,
                "optimization_hints": anchor.optimization_hints,
                "ambiguity": anchor.ambiguity,
                "confidence": anchor.confidence,
                "requires_human_confirmation": anchor.requires_human_confirmation,
                "baseline": intent::anchor_baseline(anchor),
            })
        })
        .unwrap_or(serde_json::Value::Null);
    let actual_outcome = meta_digest_text(&target_msg.content, 320, 8);
    let system_digest = meta_digest_text(
        &format!(
            "coder_mode={:?}\nobserver_mode={:?}\ncoder_provider={}\nobserver_provider={}",
            app.coder_cfg.mode,
            app.observer_cfg.mode,
            app.coder_cfg.provider,
            app.observer_cfg.provider
        ),
        320,
        8,
    );
    let task_summary = app
        .coder_intent_anchor
        .as_ref()
        .map(|anchor| anchor.goal.as_str())
        .filter(|goal| !goal.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| recent_users.last().cloned().unwrap_or_default());
    let mut available_tools = suggestion::tool_schemas_for(&app.coder_cfg.base_url);
    let tool_root = execution_root(app);
    let obligations = app.coder_session.as_ref().map(|session| {
        agent::task_obligations::project_at(
            &session.messages,
            app.project_test_cmd.as_deref(),
            tool_root.as_deref(),
        )
    });
    if let Some(obligations) = &obligations {
        obligations.bind_observer_tools(&mut available_tools);
    }
    let execution = app.coder_session.as_ref().map(|session| {
        agent::evidence_packet::project(&session.messages, app.project_test_cmd.as_deref())
    });
    let native_actions = execution.as_ref().map(|e| &e.actions);

    let work = app.work_budget.snapshot();
    let previous_assist = native_actions.and_then(|actions| {
        crate::observer_action::intervention::previous_assist(work.assists.last(), actions)
    });
    let mut budget = crate::observer_action::strategy::native_budget(&work);
    crate::observer_action::strategy::project_budget(&mut budget, obligations.as_ref(), true);
    let mut packet = json!({
        "thread_id": app.tool_root.clone().unwrap_or_else(|| "tui-session".to_string()),
        "target_message_id": format!("coder-{}", target_idx),
        "task_summary": task_summary,
        "expected_outcome": app.coder_intent_anchor.as_ref().map(|anchor| anchor.success_criteria.join("; ")).filter(|text| !text.is_empty()).unwrap_or_else(|| task_summary.clone()),
        "actual_outcome": actual_outcome,
        "failure_kind": meta_failure_kind(&target_msg.content),
        "coder_yield_reason": app.coder_yield_reason,
        "coder_mode": format!("{:?}", app.coder_cfg.mode),
        "coder_provider": app.coder_cfg.provider.to_string(),
        "coder_model": app.coder_cfg.model.clone(),
        "observer_model": app.observer_cfg.model.clone(),
        "tool_root": tool_root,
        "cur_cwd": app.coder_session.as_ref().and_then(|s| s.cur_cwd.clone()),
        "checkpoint": app.last_git_checkpoint.clone(),
        "system_prompt_digest": system_digest,
        "project_context_digest": app.project_stack_label.clone(),
        "intent_anchor": intent_anchor,
        "agents_md_digest": serde_json::Value::Null,
        "available_tools": available_tools.as_array().into_iter().flatten().map(|schema| schema["name"].clone()).collect::<Vec<_>>(),
        "tool_argument_schemas": available_tools,
        "recovery_stage": app.coder_governor.as_ref().and_then(|state| state.recovery_stage.as_deref()),
        "recent_user_messages": recent_users,
        "recent_assistant_messages": recent_assistant,
        "recent_tool_calls": native_actions,
        "execution_evidence": execution,
        "task_obligations": obligations,
        "artifact_guidance": app.coder_session.as_ref().and_then(|s| agent::evidence_packet::artifact_guidance(&s.messages)),
        "previous_assist_outcome": previous_assist,
        "work_budget": budget,
        "artifact_preservation_issue": app.work_budget.preservation_issue(),
        "recent_tool_results": recent_tool_results,
        "last_error_digest": meta_first_line(&target_msg.content, 240),
        "loop_signals": {
            "same_command_repeats": app.coder_governor.as_ref().map(|g| g.same_command_repeats),
            "same_error_repeats": app.coder_governor.as_ref().map(|g| g.same_error_repeats),
            "same_output_repeats": app.coder_governor.as_ref().map(|g| g.same_output_repeats),
            "ui_loop_depth": serde_json::Value::Null,
        },
        "approval_signals": {"policy": "tui_auto_approver", "rejections": execution.as_ref().map(|e| e.approval_rejections())},
        "packet_notes": vec![
            "tui meta-diagnose packet built from visible coder history".to_string(),
            "native tool calls and correlated results are authoritative; null means unknown".to_string(),
            "intent_anchor and recent tool results are included when available".to_string(),
        ],
    });
    if let (Some(session), Some(root)) = (&app.coder_session, tool_root.as_deref()) {
        if let Some(review) = crate::observer_action::identity_scope::project(
            &packet,
            crate::task_origin::root_user_text(&session.messages),
            root,
        ) {
            packet["identity_scope_review"] = json!(review);
        }
    }
    if let Some(session) = &app.coder_session {
        agent::context_compaction::role_memory::attach_observer(&mut packet, &session.messages);
    }
    Ok(packet)
}

// A structured incomplete outcome is authoritative even when the last branch
// did not print a failure marker (for example an unfinished authored report).
fn resolve_assist_target(
    messages: &[Message],
    completed: Option<bool>,
    streaming: bool,
    selector: &str,
) -> Result<usize, String> {
    resolve_tui_meta_target(messages, selector).or_else(|error| {
        if completed != Some(false) || streaming {
            return Err(error);
        }
        let latest = messages
            .iter()
            .rposition(|m| m.role == Role::Assistant && m.complete);
        match (parse_tui_meta_target_index(selector)?, latest) {
            (Some(selected), Some(latest)) if selected == latest => Ok(latest),
            (None, Some(latest)) => Ok(latest),
            _ => Err(error),
        }
    })
}

#[cfg(test)]
mod outcome_tests {
    use super::*;

    #[test]
    fn structured_incomplete_outcome_allows_only_the_latest_completed_reply() {
        let messages = vec![
            Message::new_complete(Role::Assistant, "older ordinary reply".into()),
            Message::new_complete(Role::Assistant, "The final report is still pending.".into()),
        ];
        assert_eq!(
            resolve_assist_target(&messages, Some(false), false, "msg:coder-1"),
            Ok(1)
        );
        assert_eq!(
            resolve_assist_target(&messages, Some(false), false, "last-fail"),
            Ok(1)
        );
        for (completed, streaming, selector) in [
            (Some(true), false, "msg:coder-1"),
            (None, false, "msg:coder-1"),
            (Some(false), true, "msg:coder-1"),
            (Some(false), false, "msg:coder-0"),
            (Some(false), false, "msg:coder-2"),
        ] {
            assert!(resolve_assist_target(&messages, completed, streaming, selector).is_err());
        }
    }
}

pub(crate) fn build_tui_next_action_prompt(
    packet: &serde_json::Value,
    lang: &str,
    reason_hint: &str,
) -> String {
    next_action_request(packet, lang, reason_hint).0
}

pub(crate) fn next_action_request(
    packet: &serde_json::Value,
    lang: &str,
    reason_hint: &str,
) -> (String, crate::observer_action::diagnostic::Output) {
    use crate::observer_action::diagnostic::Output;
    let mut role_history = agent::context_compaction::role_memory::observer_prefix(packet);
    if packet["task_obligations"]["prior_failed_revision"].is_object() {
        role_history.push_str(
            agent::context_compaction::role_memory::failed_revision::FailedRevision::GUIDANCE,
        );
        role_history.push('\n');
    }
    let language = match lang {
        "fr" => "French",
        "en" => "English",
        _ => "Japanese",
    };
    let case_review = if reason_hint == "authored_test_review" {
        if let Some(review) = crate::observer_action::test_review::prompt(packet, language) {
            return (format!("{role_history}{review}"), Output::TestReview);
        }
        "The Coder just received its first test coverage plan. Read the actual test source against the originally requested cases. Pick one uncovered assertion that would distinguish a broken implementation from a valid control. Give the Coder an actionable fixture, single change and expected public result while edit and recheck budget remains. If the tests already distinguish the stated cases, name the evidence and advance the remaining work.\n"
    } else {
        ""
    };
    let output = Output::for_packet(packet, reason_hint);
    let prompt = format!(
        "{role_history}{case_review}{}\n{}\n{}",
        crate::observer_action::intervention::prompt(packet),
        crate::observer_action::work_route::prompt(packet),
        build_next_action_body(packet, language, reason_hint, output)
    );
    (prompt, output)
}

fn build_next_action_body(
    packet: &serde_json::Value,
    lang_name: &str,
    reason_hint: &str,
    output: crate::observer_action::diagnostic::Output,
) -> String {
    use crate::observer_action::diagnostic::{self, Output};
    if let Some(handoff) = crate::observer_action::strategy::handoff_prompt(packet, lang_name) {
        return handoff;
    }
    if output == Output::Diagnostic {
        return diagnostic::prompt(packet, lang_name);
    }
    let probe = &packet["task_obligations"]["input_probe"]["check"];
    let reason_hint = if let (Some(id), Some(command)) =
        (probe["id"].as_str(), probe["command"].as_str())
    {
        format!("{reason_hint}\nThe measurements before and after the scoped edits show the same difference. The observations do not identify the effect of any one edit inside that interval. For an eligible work turn, propose verify with exec for the one-record controlled experiment. Use check_id {id} alone if available, otherwise the exact command {command}. Predict which measured fields should change if rows are counted and which should stay fixed if copied from a stored total. Direct reads to any specific missing fact. After a repair run the original declared check.")
    } else {
        reason_hint.to_owned()
    };
    let verification_hint = if packet["work_budget"]["verification_handoff"].is_object() {
        "The current verification_handoff accounts for one native exec per pending check and one authored report. Propose verify with its next exact command at tool_root while a work slot remains. If a concrete uncovered requirement needs a different action, name it and account for the checks it displaces. Carry any shortfall into the handoff.\n"
    } else {
        ""
    };
    let reason = if packet["task_obligations"]["report_repair"].is_object() {
        "authored_report"
    } else {
        reason_hint.trim()
    };
    let mut schema = json!({
        "type": "object",
        "required": ["summary", "suggestions"],
        "properties": {
            "summary": {"type":"string"},
            "primary_blocker": {"type":"string"},
            "scores": {"type":"object", "additionalProperties":{"type":"number","minimum":0,"maximum":1}},
            "response_contract": {"type":"object", "properties":{
                "required":{"type":"boolean"},
                "focus_axes":{"type":"array","items":{"enum":["correctness","security","efficiency","readability"]}},
                "note":{"type":"string"}
            }},
            "suggestions": {"type":"array", "minItems":1, "maxItems":3, "items":{
                "type":"object", "required":["kind","reason","confidence","suggested_tool","suggested_args","based_on"],
                "properties":{
                    "kind":{"enum":["search","read","edit","verify","done","clarify","abandon_path"]},
                    "reason":{"type":"string"},
                    "confidence":{"type":"number","minimum":0,"maximum":1},
                    "suggested_tool":{"type":["string","null"]},
                    "suggested_args":{"type":"object", "description":"Exact arguments supported by the packet, matching tool_argument_schemas"},
                    "based_on":{"type":"array","items":{"type":"string"}}
                }
            }},
            "quickest_check":{"type":"string"},
            "why_this_first":{"type":"string"},
            "fallback":{"type":"string"}
        }
    });
    if packet
        .pointer("/role_history/receipts/tool_observation/output_comparison")
        .is_some()
    {
        schema["properties"]["suggestions"]["items"]["properties"]["output_effect"] = json!({
            "type":"object","required":["comparison_call_id","field","observed","predicted"],
            "properties":{"comparison_call_id":{"type":"string"},"field":{"type":"string"},
                          "observed":{"type":["integer","null"]},"predicted":{"type":["integer","null"]}}
        });
    }
    let mut view = agent::current_evidence::observer_prompt_packet(packet);
    if let Some(fields) = view.as_object_mut() {
        fields.remove("previous_assist_outcome");
        fields.remove("role_history");
    }
    if let Some(obligations) = view["task_obligations"].as_object_mut() {
        obligations.remove("diagnostic_followup");
        if let Some(failure) = obligations
            .get_mut("authored_test_failure")
            .and_then(serde_json::Value::as_object_mut)
        {
            // The decision brief carries the full fixture excerpts.
            failure.remove("fixture_context");
            failure.remove("fixture_observation");
        }
        if let Some(source) = obligations
            .get_mut("task_requirements")
            .and_then(|requirements| requirements.get_mut("authored_tests"))
            .and_then(|tests| tests.get_mut("review_source"))
            .and_then(serde_json::Value::as_object_mut)
        {
            // Keep the receipt identity while the decision brief carries its bytes.
            source.remove("source");
        }
    }
    view["task_horizon"] = crate::observer_action::strategy::general_horizon(packet);
    format!(
        "This is intervention mode, not critique.\n\
Tool calls, code changes, and diff application are forbidden.\n\
{verification_hint}Compare task_obligations.minimum_delivery.minimum_coder_requests with work_budget.next_coder_requests. When little slack remains, name the missing fact before asking for a read. Favor a grounded edit or exact check when permitted. When the minimum no longer fits, identify one achievable advance and what the next iteration must finish. Use task_obligations, work_budget and task_horizon to weigh the objective, unfinished deliverables, pending checks and remaining turns. In summary or why_this_first, connect one immediate action to what it unlocks. Where the next step depends on a result, name that decision in the reason.\n\
Write all free-text explanations in {lang_name}. Keep enum values, tool names, and file paths in English.\n\
Return JSON only. No markdown. No backticks. No prose outside JSON.\n\n\
Output JSON Schema (return an instance, not this schema):\n\
{}\n\n\
Rules:\n\
- Prefer small, local, reversible actions.\n\
- Mention exact files, commands, or symbols when possible.\n\
- task_obligations is projected from the original task and native results. Its explicit artifact_scope.target_files takes precedence over a heuristic intent_anchor.target. referenced_subjects are mentioned as data, not assumed source-edit or read dependencies. Do not widen scope.\n\
- task_obligations.work_progress preserves the original human task separately from declared proof requirements. Compare the original task and acceptance_criteria with native_file_edits, pending checks and last_done_claims before saying that only documentation or verification remains. A documentation-only requirement does not erase a source repair. A zero edit count is no recorded native file write, not proof the workspace is unchanged; exec can mutate files. Successful writes and old tests do not prove semantic repair.\n\
- Read pending items within each task requirement. Choose from the actual remaining obligation: repair the artifact if needed, run a pending exact check, or author the final report once the other obligations are satisfied. Do not default to read_file.\n\
- When work_progress shows repeated observations without an edit or exec, name the concrete missing fact before proposing another read. Use the current exact region if it supports a small repair; otherwise obtain only the missing region or use no-tool clarification. A returned read is not necessarily successful diagnosis and does not authorize an invented patch.\n\
- If task_obligations.diagnostic_patch is present, weigh the saved proposal against the current goal. A suggested read is for diagnosis. A suggested patch requires a new Coder call and fresh checks.\n\
- If task_obligations.required_diagnostic_read is non-null, the next tool action must read_file that exact path. This failure location can differ from the source to repair. Do not suggest another read, edit, or check until it is observed. A no-tool clarification is allowed when uncertain.\n\
- If task_obligations.required_recheck is present, the repair already landed: propose exec of that exact command in the workspace root before more edits or a different check. A passing automatic test for another command does not resolve it. If unable to recommend the recheck, explain the blocker.\n\
- Put every final_answer.outcome_rows entry verbatim in done.summary when reporting requested before/after test outcomes. These rows come from native evidence; never invent a pass or omit an unverified result.\n\
- Use final_answer.check_facts for test counts, preserving phase, exact command and runner units. Null counts are unknown. Keep failure events distinct from failed test methods. Check that any example output states its input condition; do not turn the empty-input example into a constant result for every input.\n\
- For done, use acceptance_criteria.reference exactly in completed_acceptance, remaining_acceptance and acceptance_evidence.criterion. Provide exactly one evidence row for every completed criterion, citing current_commands verbatim or @<id> from citable_checks in the command field. Do not paraphrase references or cover only the test-related criteria. Available command choices are not proof for every criterion: decide each mapping from native evidence and leave unsupported criteria remaining. Keep the envelope concise; one primary suggestion is sufficient.\n\
- When task_obligations.report_repair is non-null, its native feedback is the current blocker. Suggest done with a corrected authored summary using final_answer and current_commands, or no-tool clarify when uncertain. Do not restart reading, editing or passed checks based on selected historical failures. Preserve exact case and spaces.\n\
- If recent_tool_results already contain useful evidence, continue from that evidence instead of restarting broad search.\n\
- execution_evidence.actions is chronological history. An earlier governor rejection is not a current blocker or a user approval rejection; use the latest action feedback and current pending checks.\n\
- Use tool_argument_schemas as the tool catalog. Shell programs such as cargo are commands for exec, not tool names.\n\
- If the only gap is a required verification, suggest kind=verify with exec and the exact required command. Do not substitute another read or append commands.\n\
- Use kind=edit only when the packet supports the exact edit arguments; otherwise read the target first.\n\
- An attempted edit or command is not a successful result. Failed automatic tests preserve the edit but do not verify it.\n\
- Read retained diagnostics as well as short digests. A source path mentioned as data does not establish that the file exists.\n\
- If the blocker is repo code, say so directly.\n\
- If the blocker is instruction/harness/tooling, say so directly.\n\
- Do not broaden into a full review.\n\
- If evidence is weak, make quickest_check purely diagnostic.\n\
- scores must be normalized 0..1 floats for: correctness, security, efficiency, readability\n\
- response_contract.required should be true when the next coder turn must explicitly accept, override, or defer your primary suggestion\n\
- response_contract.focus_axes should name the dimensions that most need attention (correctness|security|efficiency|readability)\n\
- response_contract.note should briefly explain when override/defer is acceptable\n\
- suggestions.kind must be exactly one of: search | read | edit | verify | done | clarify | abandon_path\n\
- Match kind to tool: search=search_files/glob/list_dir; read=read_file; edit=patch_file/apply_diff/write_file; verify=exec; done=done. clarify/abandon_path have no tool.\n\
- suggestions.suggested_args must be an object (or empty object)\n\
- quickest_check is an optional display string, not an object. Put tool arguments only in suggestions.suggested_args.\n\
- suggestions.based_on should cite coarse facts only: task_obligations, execution_evidence, intent_anchor, recent_tool_results, recovery_stage, failure_kind\n\
- Keep suggestions advisory-only; do not claim you already executed anything.\n\n\
reason_hint: {reason}\n\
stuck packet:\n\
<packet>\n\
{}\n\
</packet>",
        schema,
        agent::context_compaction::render(&view)
    )
}

fn diagnostic_lines(content: &str) -> Vec<String> {
    // Preserve actionable failure lines hidden behind diff/output preambles.
    // These are quoted observations, not an execution-success signal.
    content
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.starts_with("Error:")
                || line.starts_with("error:")
                || line.starts_with("FAILED (")
                || line.starts_with("[auto-test]")
                || line.starts_with("Required now:")
                || line.starts_with("fatal:")
        })
        .take(4)
        .map(|line| line.chars().take(360).collect())
        .collect()
}
pub(super) fn execution_root(app: &App) -> Option<String> {
    let root = app.tool_root.as_deref()?.trim();
    if root.is_empty() {
        return None;
    }
    crate::exec::canonical_cwd(Some(root)).or_else(|| {
        // Replay fixtures can supply an absolute workspace label without a
        // real directory. Receipts still have to match that exact label.
        std::path::absolute(root)
            .ok()?
            .into_os_string()
            .into_string()
            .ok()
    })
}
