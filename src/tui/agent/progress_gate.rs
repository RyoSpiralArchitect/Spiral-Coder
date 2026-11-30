use super::{
    canonicalize_tool_call_command, classify_verify_level, compact_one_line,
    infer_fix_existing_focus, is_observation_tool, parse_exec_command_from_args, ArtifactMode,
    FixExistingFocus, RecoveryStage, TaskHarness, TaskLane, ToolCallData, Value,
};
use crate::execution_evidence::exec_may_have_run;

pub(in super::super) fn build_progress_gate_block(
    harness: TaskHarness,
    tc: &ToolCallData,
    messages: &[Value],
    recovery_stage: Option<RecoveryStage>,
    test_cmd: Option<&str>,
    last_mutation_step: Option<usize>,
    file_tool_consec_failures: usize,
) -> Option<String> {
    if let Some(issue) = super::super::requirement_proof::mutation_issue(tc, messages, test_cmd) {
        return Some(issue);
    }
    if super::super::requirement_proof::is_pending_baseline(tc, messages, test_cmd) {
        return None;
    }
    if harness.artifact_mode == ArtifactMode::ExistingFiles
        && matches!(harness.lane, TaskLane::FixExisting | TaskLane::EditExisting)
        && recovery_stage != Some(RecoveryStage::Diagnose)
    {
        let context = super::super::exec_verification::ExecVerificationContext::from_messages(
            test_cmd, messages,
        );
        let edits =
            super::super::edit_failure::EditFailureMemory::from_messages(messages, &context);
        if !edits.needs_target_read(&tc.name, &tc.arguments) {
            if let Some(block) = super::super::observation_stall::block(messages, tc) {
                return Some(block);
            }
        }
    }
    if recovery_stage != Some(RecoveryStage::Fix) {
        return None;
    }
    if harness.artifact_mode == ArtifactMode::ObserveOnly {
        return None;
    }

    let task = crate::task_origin::current_task_messages(messages);
    let history =
        super::super::meta_harness::observation_window_since_last_mutation(task, test_cmd);
    if file_tool_consec_failures > 0 {
        let context = super::super::exec_verification::ExecVerificationContext::from_messages(
            test_cmd, messages,
        );
        let edits =
            super::super::edit_failure::EditFailureMemory::from_messages(messages, &context);
        if edits.needs_target_read(&tc.name, &tc.arguments) {
            return None;
        }
    }
    let verify_without_mutation = harness.artifact_mode == ArtifactMode::ExistingFiles
        && last_mutation_step.is_none()
        && tc.name == "exec"
        && parse_exec_command_from_args(tc.arguments.as_str())
            .and_then(|command| classify_verify_level(command.as_str(), test_cmd))
            .is_some();
    if !verify_without_mutation && !is_observation_tool(tc.name.as_str()) {
        return None;
    }
    if verify_without_mutation && !has_executed_command(messages, tc) {
        // The first baseline check can locate the failure. Unrelated successful
        // observations and rejected attempts cannot make it a verification rerun.
        return None;
    }

    let attempted = canonicalize_tool_call_command(tc.name.as_str(), tc.arguments.as_str())
        .unwrap_or_else(|| {
            format!(
                "{}({})",
                tc.name,
                compact_one_line(tc.arguments.as_str(), 120)
            )
        });
    let attempted_line = format!(
        "Attempted next action: {}",
        compact_one_line(&attempted, 180)
    );
    let prior_same_blocks = task
        .iter()
        .filter(|message| {
            message.get("role").and_then(Value::as_str) == Some("tool")
                && message["content"].as_str().is_some_and(|content| {
                    content.contains("GOVERNOR BLOCKED") && content.contains(&attempted_line)
                })
        })
        .count();
    let escalation = if prior_same_blocks == 0 {
        String::new()
    } else {
        let mut escalation = format!(
            "This exact call was already governor-blocked {prior_same_blocks} time(s). Do not retry it.\n"
        );
        let attempted_read = if tc.name == "read_file" {
            serde_json::from_str::<Value>(tc.arguments.as_str())
                .ok()
                .and_then(|args| {
                    args.get("path")
                        .and_then(Value::as_str)
                        .map(|path| super::fix_existing::normalize_observed_path(path))
                })
        } else {
            None
        };
        let cached = attempted_read.as_ref().and_then(|path| {
            super::fix_existing::successful_full_read_contents(messages)
                .get(path)
                .map(|body| (path.clone(), body.clone()))
        });
        if let Some((path, body)) = cached {
            let mut excerpt = compact_one_line(&body, 400);
            if excerpt.trim().is_empty() {
                excerpt = "(empty file)".to_string();
            }
            escalation.push_str(&format!(
                "`{path}` was already read in full: re-reading it stays blocked in this phase. Latest observed contents: {excerpt}\n"
            ));
        } else {
            escalation.push_str(
                "If the target path may not exist, first run `list_dir` on its parent directory or `search_files` for the symbol to confirm the real location.\n",
            );
        }
        escalation
    };
    if !verify_without_mutation {
        if harness.lane == TaskLane::FixExisting
            && !history.searched
            && super::super::explicit_edit_scope::symbol_lookup(
                crate::task_origin::root_user_text(task),
                tc,
            )
        {
            return None;
        }
        let same_successes = super::super::observation_key::key(&tc.name, &tc.arguments)
            .and_then(|key| history.by_command.get(&key))
            .copied()
            .unwrap_or(0);
        let allow_first_target_read = harness.artifact_mode == ArtifactMode::ExistingFiles
            && tc.name == "read_file"
            && (same_successes == 0
                || (serde_json::from_str::<Value>(&tc.arguments)
                    .ok()
                    .is_some_and(|args| {
                        args.get("start_line").is_some() || args.get("end_line").is_some()
                    })
                    && !super::super::observation_stall::previously_observed(messages, tc)));
        if allow_first_target_read {
            // Listing the project and reading its manifest do not inspect the
            // implementation. Focus inference is a hint, not proof it was read.
            return None;
        }
        if harness.lane == TaskLane::FixExisting
            && super::super::observed_symbol::can_locate(task, tc, &history)
        {
            return None;
        }
        if same_successes == 0 && history.total_successes_since_mutation < 2 {
            return None;
        }
    } else if history.total_successes_since_mutation < 2 {
        return None;
    }

    if let Some(hint) =
        super::super::recovery_focus::RecoveryFocus::from_messages(messages, None, test_cmd).hint()
    {
        return Some(format!(
            "[Progress Gate]\n{attempted_line}\nThis observation does not resolve the current failure. {escalation}\n{hint}\nChoose a bounded action that addresses that failure within the original task scope. The diagnostic location is not permission to edit a supplied test."
        ));
    }
    let fix_focus = infer_fix_existing_focus(messages);
    if let Some(FixExistingFocus::ReadImplementation(path)) = fix_focus.as_ref() {
        return Some(format!(
            "[Progress Gate]\n\
Task lane: {}\n\
Recovery stage is already `fix`.\n\
Attempted next action: {}\n\
Successful observation commands so far: {}\n\
This is stalled progress, not forward motion.\n\
{}\
Required now: read `{}` now to inspect the implementation before patching.\n\
Do NOT rerun verification or widen search until `{}` is read.\n\
Do NOT call the same observation tool on the same target again until the target changes or a mutation lands.",
            harness.lane_label(),
            compact_one_line(&attempted, 180),
            history.total_successes_since_mutation,
            escalation,
            compact_one_line(path, 140),
            compact_one_line(path, 140),
        ));
    }

    let next_action = match harness.artifact_mode {
        ArtifactMode::ExistingFiles => match harness.lane {
            TaskLane::BenchmarkPlan => {
                "patch the smallest benchmark spec/fixture update now with `patch_file` or `apply_diff`".to_string()
            }
            _ => match fix_focus.as_ref() {
                Some(FixExistingFocus::PatchImplementation(path)) => format!(
                    "apply the smallest edit now with `patch_file` or `apply_diff` on `{}`",
                    compact_one_line(path, 140)
                ),
                _ => "apply the smallest edit now with `patch_file` or `apply_diff`".to_string(),
            },
        },
        ArtifactMode::NewFiles => {
            "create the requested file now with `write_file` or a minimal `exec`".to_string()
        }
        ArtifactMode::NewRepo => {
            "create the requested repo/project artifact now with `write_file` or `exec`".to_string()
        }
        ArtifactMode::ObserveOnly => unreachable!(),
    };
    let verify_hint = if verify_without_mutation {
        test_cmd
            .filter(|cmd| !cmd.trim().is_empty())
            .map(|cmd| {
                format!(
                    "Do NOT run `{}` again before a mutation lands. Read the strongest target or patch now.\n",
                    compact_one_line(cmd, 140)
                )
            })
            .unwrap_or_else(|| {
                "Do NOT rerun verification before a mutation lands. Read the strongest target or patch now.\n".to_string()
            })
    } else {
        test_cmd
            .filter(|cmd| !cmd.trim().is_empty())
            .map(|cmd| format!("If the artifact is already present, run the configured verification command now: `{}`.\n", compact_one_line(cmd, 140)))
            .unwrap_or_else(|| {
                "If you believe the artifact is already present, run a real command that proves it before `done`.\n".to_string()
            })
    };

    Some(format!(
        "[Progress Gate]\n\
Task lane: {}\n\
Recovery stage is already `fix`.\n\
Attempted next action: {}\n\
Successful observation commands so far: {}\n\
This is stalled progress, not forward motion.\n\
{}\
Required now: {}.\n\
{}\
Do NOT call the same observation tool on the same target again until the target changes or a mutation lands.",
        harness.lane_label(),
        compact_one_line(&attempted, 180),
        history.total_successes_since_mutation,
        escalation,
        next_action,
        verify_hint
    ))
}

fn has_executed_command(messages: &[Value], attempted: &ToolCallData) -> bool {
    let Some(command) = parse_exec_command_from_args(&attempted.arguments) else {
        return false;
    };
    let mut matching_ids = std::collections::HashSet::new();
    for message in messages {
        match message.get("role").and_then(Value::as_str) {
            Some("assistant") => {
                for call in message
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let function = &call["function"];
                    if function["name"].as_str() == Some("exec")
                        && function["arguments"]
                            .as_str()
                            .and_then(parse_exec_command_from_args)
                            .is_some_and(|previous| previous.trim() == command.trim())
                    {
                        if let Some(id) = call["id"].as_str() {
                            matching_ids.insert(id);
                        }
                    }
                }
            }
            Some("tool") => {
                if message["tool_call_id"]
                    .as_str()
                    .is_some_and(|id| matching_ids.remove(id))
                    && exec_may_have_run(message["content"].as_str().unwrap_or(""))
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(messages: &mut Vec<Value>, name: &str, args: Value, content: &str) {
        let id = format!("call_{}", messages.len());
        messages.push(json!({"role":"assistant", "tool_calls":[{
            "id":id, "type":"function", "function": {
                "name":name, "arguments":args.to_string()
            }
        }]}));
        messages.push(json!({"role":"tool", "tool_call_id":id, "content":content}));
    }

    fn observed_project(manifest: &str) -> Vec<Value> {
        let mut messages = Vec::new();
        tool(
            &mut messages,
            "list_dir",
            json!({"dir":"."}),
            "[list_dir] src/",
        );
        tool(
            &mut messages,
            "read_file",
            json!({"path":manifest}),
            "[manifest] package metadata",
        );
        messages
    }

    fn blocked(messages: &[Value], name: &str, arguments: Value) -> Option<String> {
        build_progress_gate_block(
            TaskHarness {
                lane: TaskLane::FixExisting,
                artifact_mode: ArtifactMode::ExistingFiles,
            },
            &ToolCallData {
                thought_signature: None,
                id: "next".into(),
                name: name.into(),
                arguments: arguments.to_string(),
            },
            messages,
            Some(RecoveryStage::Fix),
            Some("cargo test 2>&1"),
            None,
            0,
        )
    }

    #[test]
    fn repeated_ranges_need_no_failure_but_diagnosis_and_new_ranges_remain_open() {
        let mut messages = vec![];
        let args = json!({"path":"src/lib.rs","start_line":1,"end_line":20});
        for _ in 0..2 {
            tool(
                &mut messages,
                "read_file",
                args.clone(),
                "[src/lib.rs] (30 lines, 100 bytes) [range: lines 1-20; partial file]\nsame body",
            );
        }
        let call = ToolCallData {
            thought_signature: None,
            id: "next".into(),
            name: "read_file".into(),
            arguments: args.to_string(),
        };
        let harness = TaskHarness {
            lane: TaskLane::FixExisting,
            artifact_mode: ArtifactMode::ExistingFiles,
        };
        assert!(
            build_progress_gate_block(harness, &call, &messages, None, None, None, 0).is_some()
        );
        assert!(build_progress_gate_block(
            harness,
            &call,
            &messages,
            Some(RecoveryStage::Diagnose),
            None,
            None,
            0
        )
        .is_none());
        let read_only = TaskHarness {
            lane: TaskLane::ReadOnlyObserve,
            artifact_mode: ArtifactMode::ObserveOnly,
        };
        assert!(
            build_progress_gate_block(read_only, &call, &messages, None, None, None, 0).is_none()
        );
        let next_range = ToolCallData {
            arguments: json!({"path":"src/lib.rs","start_line":21,"end_line":30}).to_string(),
            ..call
        };
        assert!(build_progress_gate_block(
            harness,
            &next_range,
            &messages,
            Some(RecoveryStage::Fix),
            None,
            None,
            0
        )
        .is_none());
    }

    #[test]
    fn failed_edit_allows_one_target_reread_after_unrelated_diagnostics() {
        for path in [
            ".spiral-coder/tui_replay.json",
            "docs/plan.md",
            "src/lib.rs",
        ] {
            let mut messages =
                vec![json!({"role":"user","content":"Repair the existing artifact"})];
            let read = json!({"path":path});
            let output = format!("[{path}] (2 lines, 30 bytes)\noriginal content");
            tool(&mut messages, "read_file", read.clone(), &output);
            tool(
                &mut messages,
                "patch_file",
                json!({"path":path,"search":"missing","replace":"after"}),
                "ERROR: search string not found",
            );
            tool(
                &mut messages,
                "exec",
                json!({"command":"pwd"}),
                "OK (exit_code: 0)\n/tmp/work",
            );
            let attempt = ToolCallData {
                thought_signature: None,
                id: "next".into(),
                name: "read_file".into(),
                arguments: json!({"path":format!("./{path}")}).to_string(),
            };
            let check = |messages: &[Value]| {
                build_progress_gate_block(
                    TaskHarness {
                        lane: TaskLane::BenchmarkPlan,
                        artifact_mode: ArtifactMode::ExistingFiles,
                    },
                    &attempt,
                    messages,
                    Some(RecoveryStage::Fix),
                    None,
                    None,
                    1,
                )
            };
            assert!(check(&messages).is_none(), "failed target reread: {path}");
            tool(&mut messages, "read_file", read.clone(), "GOVERNOR BLOCKED");
            assert!(
                check(&messages).is_none(),
                "blocked read cannot consume diagnosis"
            );
            tool(
                &mut messages,
                "read_file",
                json!({"path":format!("./{path}")}),
                &output,
            );
            assert!(
                check(&messages).is_some(),
                "successful diagnosis must not allow endless rereads"
            );
        }
    }

    #[test]
    fn scoped_repair_can_locate_one_symbol_after_orientation() {
        let task = "Repair the CLI.\nAllowed paths only:\n- src/main.rs\n- docs/usage.md";
        let mut history = vec![json!({"role":"user","content":task})];
        history.extend(observed_project("Cargo.toml"));
        let lookup = json!({"dir":"src","pattern":"TuiReplay"});
        let search = |h: &[Value], q: Value| blocked(h, "search_files", q);
        for pattern in ["Command::Replay", "router.commands.replay"] {
            let qualified = json!({"dir":"src/main.rs","pattern":pattern});
            assert!(search(&history, qualified.clone()).is_none(), "{pattern}");
            let mut searched = history.clone();
            tool(
                &mut searched,
                "search_files",
                qualified.clone(),
                "[search_files] No matches",
            );
            assert!(search(&searched, qualified).is_some());
        }
        for q in [
            json!({"dir":".","pattern":"TuiReplay"}),
            json!({"dir":"tests","pattern":"TuiReplay"}),
            json!({"dir":"src","pattern":"Command::Replay"}),
            json!({"dir":"src/other.rs","pattern":"Command::Replay"}),
            json!({"dir":"src/main.rs","pattern":"Command::::Replay"}),
            json!({"dir":"src/main.rs","pattern":"Command::Replay()"}),
            json!({"dir":"src/main.rs","pattern":"router.*"}),
            json!({"dir":"src/main.rs","pattern":"Command::"}),
            json!({"dir":"src","pattern":"*"}),
            json!({"dir":"src","pattern":"a b"}),
        ] {
            assert!(search(&history, q).is_some());
        }
        assert!(
            search(&history, lookup.clone()).is_none(),
            "first scoped symbol lookup was rejected"
        );
        tool(
            &mut history,
            "search_files",
            lookup.clone(),
            "GOVERNOR BLOCKED",
        );
        assert!(search(&history, lookup.clone()).is_none());
        tool(
            &mut history,
            "search_files",
            lookup.clone(),
            "[search_files] No matches for 'TuiReplay'",
        );
        assert!(search(&history, lookup).is_some());
        assert!(search(
            &history,
            json!({"dir":"src/main.rs","pattern":"AnotherSymbol"})
        )
        .is_some());
    }

    #[test]
    fn resumed_progress_allows_unread_implementation_after_project_orientation() {
        for (manifest, source) in [
            ("Cargo.toml", "src/lib.rs"),
            ("package.json", "lib/handler.js"),
            ("pyproject.toml", "app/handler.py"),
        ] {
            let mut messages = observed_project(manifest);
            assert!(
                blocked(&messages, "read_file", json!({"path":source})).is_none(),
                "first implementation read must not depend on a heuristic selecting the target"
            );
            tool(
                &mut messages,
                "read_file",
                json!({"path":source}),
                "[source] implementation",
            );
            assert!(
                blocked(&messages, "read_file", json!({"path":source})).is_some(),
                "unchanged repeated reads still need a different next action"
            );
        }
    }

    #[test]
    fn repeated_block_for_same_attempt_escalates_to_path_confirmation() {
        let mut messages = observed_project("Cargo.toml");
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/missing.rs"}),
            "[src/missing.rs] (2 lines, 20 bytes)\nx",
        );
        tool(
            &mut messages,
            "exec",
            json!({"command":"cargo test 2>&1"}),
            "FAILED (exit_code: 1)\nstdout:\ntest failed",
        );
        let attempt = |msgs: &[Value]| blocked(msgs, "read_file", json!({"path":"src/missing.rs"}));
        let first = attempt(&messages).expect("repeat read is gated");
        assert!(!first.contains("already governor-blocked"), "{first}");
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/missing.rs"}),
            &format!("GOVERNOR BLOCKED\n\n{first}"),
        );
        let second = attempt(&messages).expect("same attempt still gated");
        assert!(
            second.contains("already governor-blocked 1 time(s)"),
            "{second}"
        );
        assert!(
            second.contains("already read in full")
                && second.contains("Latest observed contents")
                && second.contains("x"),
            "already-read path must inject its cached contents: {second}"
        );
        assert!(
            !second.contains("list_dir") && !second.contains("search_files"),
            "cached injection replaces the location hint: {second}"
        );
    }

    #[test]
    fn repeated_block_on_ranged_read_keeps_location_hint() {
        let mut messages = vec![crate::task_origin::user_message(
            "Repair src/big.rs",
            crate::task_origin::MessageOrigin::User,
        )];
        messages.extend(observed_project("Cargo.toml"));
        tool(
            &mut messages,
            "exec",
            json!({"command":"cargo test 2>&1"}),
            "FAILED (exit_code: 1)\nstdout:\ntest failed",
        );
        // A failed exec clears observation history, so the partial read must
        // come after it to count as previously observed.
        let ranged_args = json!({"path":"src/big.rs","start_line":1,"end_line":20});
        tool(
            &mut messages,
            "read_file",
            ranged_args.clone(),
            "[src/big.rs] (500 lines, 9000 bytes) [range: lines 1-20; partial file]\nbody",
        );
        let attempt = |msgs: &[Value]| blocked(msgs, "read_file", ranged_args.clone());
        let first = attempt(&messages).expect("repeat ranged read is gated");
        tool(
            &mut messages,
            "read_file",
            ranged_args.clone(),
            &format!("GOVERNOR BLOCKED\n\n{first}"),
        );
        let second = attempt(&messages).expect("same ranged attempt still gated");
        assert!(
            second.contains("list_dir") && second.contains("search_files"),
            "a partial read must not claim the whole file is known: {second}"
        );
        assert!(!second.contains("already read in full"), "{second}");
    }

    #[test]
    fn repeated_block_injects_last_full_read_not_later_partial() {
        let mut messages = observed_project("Cargo.toml");
        tool(
            &mut messages,
            "exec",
            json!({"command":"cargo test 2>&1"}),
            "FAILED (exit_code: 1)\nstdout:\ntest failed",
        );
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/full.rs"}),
            "[src/full.rs] (2 lines, 20 bytes)\nfull body",
        );
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/full.rs","start_line":1,"end_line":1}),
            "[src/full.rs] (2 lines, 20 bytes) [range: lines 1-1; partial file]\nfull",
        );
        let attempt = |msgs: &[Value]| blocked(msgs, "read_file", json!({"path":"src/full.rs"}));
        let first = attempt(&messages).expect("repeat read is gated");
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/full.rs"}),
            &format!("GOVERNOR BLOCKED\n\n{first}"),
        );
        let second = attempt(&messages).expect("same attempt still gated");
        assert!(
            second.contains("full body"),
            "the authenticated full read must be injected, not the later partial: {second}"
        );
    }

    #[test]
    fn repeated_block_skips_failed_read_results() {
        let mut messages = observed_project("Cargo.toml");
        tool(
            &mut messages,
            "exec",
            json!({"command":"cargo test 2>&1"}),
            "FAILED (exit_code: 1)\nstdout:\ntest failed",
        );
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/ghost.rs"}),
            "[src/ghost.rs] (1 lines, 10 bytes)\nseen once",
        );
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/ghost.rs"}),
            "ERROR reading 'src/ghost.rs': file deleted between reads",
        );
        let attempt = |msgs: &[Value]| blocked(msgs, "read_file", json!({"path":"src/ghost.rs"}));
        let first = attempt(&messages).expect("repeat read is gated");
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/ghost.rs"}),
            &format!("GOVERNOR BLOCKED\n\n{first}"),
        );
        let second = attempt(&messages).expect("same attempt still gated");
        assert!(
            second.contains("seen once"),
            "the last authenticated full read is still injectable: {second}"
        );
        assert!(!second.contains("ERROR reading"), "{second}");
    }

    #[test]
    fn repeated_block_matches_cached_read_across_dot_slash_alias() {
        let mut messages = observed_project("Cargo.toml");
        tool(
            &mut messages,
            "read_file",
            json!({"path":"./src/missing.rs"}),
            "[./src/missing.rs] (2 lines, 20 bytes)\naliased body",
        );
        tool(
            &mut messages,
            "exec",
            json!({"command":"cargo test 2>&1"}),
            "FAILED (exit_code: 1)\nstdout:\ntest failed",
        );
        // Same canonical attempted call as the `./` read via an explicit prior
        // block, then a raw `src/` spelling retry must still find the cache.
        let attempt = |msgs: &[Value]| blocked(msgs, "read_file", json!({"path":"src/missing.rs"}));
        let first = attempt(&messages).expect("repeat read is gated");
        tool(
            &mut messages,
            "read_file",
            json!({"path":"src/missing.rs"}),
            &format!("GOVERNOR BLOCKED\n\n{first}"),
        );
        let second = attempt(&messages).expect("same attempt still gated");
        assert!(
            second.contains("aliased body"),
            "normalized path lookup must find the ./ read: {second}"
        );
    }

    #[test]
    fn repeated_block_for_non_read_attempt_still_points_at_location_tools() {
        let mut messages = observed_project("Cargo.toml");
        tool(
            &mut messages,
            "list_dir",
            json!({"dir":"src"}),
            "[list_dir: 'src' ・ 2 item(s)]\nlib.rs\ntui/",
        );
        tool(
            &mut messages,
            "exec",
            json!({"command":"cargo test 2>&1"}),
            "FAILED (exit_code: 1)\nstdout:\ntest failed",
        );
        let attempt = |msgs: &[Value]| blocked(msgs, "list_dir", json!({"dir": "src"}));
        let first = attempt(&messages).expect("repeat observation is gated");
        tool(
            &mut messages,
            "list_dir",
            json!({"dir": "src"}),
            &format!("GOVERNOR BLOCKED\n\n{first}"),
        );
        let second = attempt(&messages).expect("same attempt still gated");
        assert!(
            second.contains("already governor-blocked 1 time(s)"),
            "{second}"
        );
        assert!(
            second.contains("list_dir") && second.contains("search_files"),
            "{second}"
        );
        assert!(!second.contains("blacklisted"), "{second}");
    }

    #[test]
    fn resumed_progress_allows_first_baseline_check_but_blocks_unchanged_rerun() {
        let command = "cargo test 2>&1";
        let mut messages = observed_project("Cargo.toml");
        assert!(
            blocked(&messages, "exec", json!({"command":command})).is_none(),
            "first baseline execution cannot be called a rerun"
        );
        tool(
            &mut messages,
            "exec",
            json!({"command":command}),
            "GOVERNOR BLOCKED [Plan Gate]",
        );
        assert!(
            blocked(&messages, "exec", json!({"command":command})).is_none(),
            "a pre-execution rejection is not a baseline run"
        );
        tool(
            &mut messages,
            "exec",
            json!({"command":command}),
            "FAILED (exit_code: 1)\nstdout:\ntest failed",
        );
        assert!(blocked(&messages, "exec", json!({"command":command})).is_some());
    }
}
