//! Relate pending deliverables to retained read receipts and the known request floor.
use crate::file_tools::read_range;
use crate::tui::agent::evidence_packet::{result_reaches_excerpt_limit, ExecutionPacket};
use serde_json::{json, Value};

mod closure;

fn sample(rows: &[Value], project: impl Fn(&Value) -> Option<Value>) -> Value {
    let items: Vec<_> = rows.iter().filter_map(project).take(3).collect();
    json!({"items": items, "omitted": rows.len() - items.len()})
}

pub(in crate::observer_action) fn current_read(packet: &Value, path: &str) -> Value {
    let Some(actions) = packet["execution_evidence"]["actions"].as_array() else {
        return Value::Null;
    };
    let root = packet["tool_root"].as_str();
    let Some(target) = crate::task_scope::relative_path(path, root) else {
        return Value::Null;
    };
    let receipt = actions.iter().rev().find_map(|a| {
        let args = &a["arguments"];
        let argument = args["path"].as_str()?;
        if a["tool"] != "read_file"
            || a["executed"] != true
            || a["freshness"] != "current"
            || a["succeeded"] == false
            || crate::task_scope::relative_path(argument, root)? != target
        {
            return None;
        }
        let id = a["call_id"]
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= 160)?;
        let (extent, complete_lines) = if a["read_excerpt"].is_object() {
            (
                "partial_file",
                a["read_excerpt"]["observer_complete_lines"].clone(),
            )
        } else {
            let output = a["result"].as_str()?;
            let lines = if result_reaches_excerpt_limit(output) {
                // Only this call's validated full tool result can certify a cap-sized prefix.
                serde_json::from_value::<read_range::ObservedLines>(a.get("read_extent")?.clone())
                    .ok()?
            } else {
                read_range::observed_lines(args, output)?
            };
            let extent = if !lines.truncated
                && (lines.file_lines == 0 || lines.complete_lines == Some([1, lines.file_lines]))
            {
                "full_file"
            } else {
                "bounded_read"
            };
            (extent, json!(lines.complete_lines))
        };
        let mut read =
            json!({"call_id":id, "native_excerpt":extent, "complete_lines":complete_lines});
        if let Some(coder) = a["read_excerpt"].get("coder_complete_lines") {
            read["coder_complete_lines"] = coder.clone();
        }
        Some(read)
    });
    receipt.unwrap_or_else(|| json!("no_confirmed_current_read"))
}

/// Choose one clipped, current read of an outstanding artifact. Freeform tasks
/// without named targets use the most recent eligible result in the session.
pub(crate) fn attach_read_window(packet: &mut Value, evidence: &ExecutionPacket) {
    let root = packet["tool_root"].as_str();
    let obligations = &packet["task_obligations"];
    let requirements = &obligations["task_requirements"];
    let targets = if requirements["declared"] == true {
        requirements["pending_artifact_paths"].as_array()
    } else {
        obligations["artifact_scope"]["target_files"].as_array()
    };
    let window = evidence
        .actions
        .iter()
        .filter_map(|action| {
            let excerpt = action.read_excerpt.as_ref()?;
            let quote = excerpt.continuation.as_ref()?;
            let path = crate::task_scope::relative_path(action.arguments["path"].as_str()?, root)?;
            if targets.is_some_and(|paths| {
                !paths
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|p| crate::task_scope::relative_path(p, root).as_ref() == Some(&path))
            }) {
                return None;
            }
            Some((
                action.result_step?,
                action.call_id.as_str(),
                path,
                excerpt,
                quote,
            ))
        })
        .max_by_key(|(step, ..)| *step);
    if let Some((_, call_id, path, coverage, quote)) = window {
        packet["execution_evidence"]["retained_source_window"] =
            json!({"call_id":call_id, "path":path, "coverage":coverage, "quote":quote});
    }
}

fn project(packet: &Value, focused: bool) -> Value {
    let o = &packet["task_obligations"];
    let Some(task) = o["work_progress"]["original_human_task"]["text"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
    else {
        return json!({"scope":"unknown"});
    };
    let requirements = &o["task_requirements"];
    let declared = requirements["declared"].as_bool();
    let pending = o["pending_exact_checks"].as_array().map(Vec::len);
    let slots = packet["work_budget"]["next_coder_requests"].as_u64();
    let floor = o["minimum_delivery"]["minimum_coder_requests"].as_u64();
    let mut outlook = json!({
        "pending_exact_check_count":pending, "coder_requests_left":slots, "minimum_coder_requests":floor,
        "minimum_request_shortfall":floor.zip(slots).map(|(needed, available)| needed.saturating_sub(available)),
    });
    if let Some(window) = packet["execution_evidence"].get("retained_source_window") {
        outlook["retained_source_window"] = window.clone();
    }
    if let Some(carry) = packet["work_budget"].get("verification_carry") {
        outlook["verification_carry"] = carry.clone();
    }
    if let Some(closeout) = closure::project(packet) {
        outlook["documentation_closeout"] = json!(closeout);
    }
    if let Some(candidate) = packet["execution_evidence"].get("last_edit_comparison") {
        outlook["last_attempted_edit"] = candidate.clone();
    }
    if focused {
        if let Some(last) = packet["execution_evidence"]["actions"]
            .as_array()
            .and_then(|a| a.last())
            .filter(|a| a["executed"] == false)
        {
            outlook["latest_unexecuted_action"] =
                json!(super::disposition(Some(false), last["result"].as_str()));
        }
    }
    let path_status = |v: &Value| {
        let path = v.as_str().filter(|p| !p.is_empty() && p.len() <= 240)?;
        Some(json!({"path":path, "current_read":current_read(packet,path)}))
    };
    if declared == Some(true) {
        outlook["scope"] = json!("declared_requirements");
        if focused {
            outlook["pending_artifacts"] = requirements["pending_artifact_paths"]
                .as_array()
                .map(|rows| sample(rows, path_status))
                .unwrap_or_default();
        }
    } else if let Some(rows) = o["artifact_scope"]["target_files"].as_array() {
        // A human target list identifies scope. It carries no per-path completion test.
        outlook["scope"] = json!("human_target_list");
        outlook["scoped_targets"] = sample(rows, path_status);
    } else {
        outlook["scope"] = json!(if declared == Some(false) {
            "human_prose"
        } else {
            "unknown"
        });
        let text: String = task.trim_start().chars().take(160).collect();
        outlook["human_task_excerpt"] = json!({"text":text,"truncated":task.trim_start().len() > text.len()
            || o["work_progress"]["original_human_task"]["truncated"] == true});
        let criteria = o["acceptance_criteria"]
            .as_array()
            .filter(|rows| !rows.is_empty());
        if let Some(rows) = criteria {
            outlook["admitted_plan_criteria"] = sample(rows, |row| {
                let s = row["criterion"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 200)?;
                Some(json!(s))
            });
        }
    }
    outlook
}

fn render(packet: &Value, focused: bool) -> String {
    let outlook = project(packet, focused);
    let budget = match (outlook["coder_requests_left"].as_u64(), outlook["minimum_coder_requests"].as_u64()) {
        (Some(slots), Some(floor)) => format!(" In the primary reason use {slots} remaining slots against a minimum of {floor}. Each tool takes its own slot, including each file edit. Reserve the report. Name the exact checks and any unfinished artifact you must carry to the next iteration."),
        _ => String::new(),
    };
    let source = if outlook["retained_source_window"].is_object() {
        " Start why_this_first with the visible line and failed result that support your diagnosis. If that line accounts for the failure, offer a minimal edit using its actual bytes. For an optional read give two plausible findings that lead to different edits, and target the smallest interval that can distinguish them. Use coder_read_gaps to separate unread lines from lines available to the Coder. For a diff compare all original context lines."
    } else {
        ""
    };
    let replay = packet["task_obligations"]["task_requirements"]["pending_artifact_paths"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(outlook["retained_source_window"].get("path"))
        .filter_map(Value::as_str)
        .any(crate::tui_replay::is_replay_spec);
    let replay = if replay {
        " When adding a replay case, copy the input shape of a working case that exercises the same behavior. Include top-level coder_messages with a completed failure-like assistant reply. The optional selector chooses that reply. Checks assert the selected target."
    } else {
        ""
    };
    let follow_up = if outlook["retained_source_window"]["follow_up_read"]
        ["unobserved_line_ranges_left"]
        == json!([])
    {
        " Use the returned follow-up lines with the earlier continuation and the recorded check to decide whether another read of this file would change the repair."
    } else {
        ""
    };
    let closeout = if outlook["documentation_closeout"].is_object() {
        " Use documentation_closeout to plan the remaining guide edit and exact checks. Follow its mandatory prerequisite first when listed. Once the current diagnosis permits the guide edit, use a current literal anchor when available. If a read is needed, limit it to the missing anchor or required diagnosis and name the work it displaces. A write receipt records a changed artifact. Run the listed checks after the final edit before reporting verified outcomes."
    } else {
        ""
    };
    format!("[Task outlook]\n{outlook}\nGround the primary action in a current observation. When choosing an edit, cite the literal existing anchor or the structural precondition. When choosing a read, identify the missing fact and how either outcome changes the edit.{source}{follow_up}{replay}{closeout}{budget}\n")
}

pub(crate) fn task_outlook(packet: &Value) -> String {
    render(packet, false)
}

/// Focused test review omits the full route's artifact inventory.
pub(crate) fn focused_task_outlook(packet: &Value) -> String {
    render(packet, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::agent::evidence_packet::ACTION_RESULT_CHAR_LIMIT;
    use crate::tui::agent::{evidence_packet, task_obligations};

    fn packet(messages: &[Value]) -> Value {
        let evidence = evidence_packet::project(messages, None);
        let mut packet = json!({"task_obligations":task_obligations::project(messages,None),
            "execution_evidence":evidence,
            "work_budget":{"next_coder_requests":3}});
        attach_read_window(&mut packet, &evidence);
        packet
    }

    #[test]
    fn documentation_closeout_uses_current_native_write_and_charges_prerequisite() {
        let task = json!({"version":1,"requirements":[{
            "id":"ship","description":"Correct the settings and document the new behavior.",
            "artifacts":[{"kind":"source","path":"settings.py"},{"kind":"documentation","path":"docs/settings.md"}],
            "checks":[{"command":"python3 -B -S -m unittest discover -s tests -v"}]
        }]});
        let mut messages = vec![
            json!({"role":"user","content":format!("Finish the parser.\n<task_requirements>\n{task}\n</task_requirements>")}),
        ];
        let exchange = |messages: &mut Vec<Value>,
                        id: &str,
                        tool: &str,
                        args: Value,
                        result: &str| {
            messages.push(json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":tool,"arguments":args.to_string()}}]}));
            messages.push(json!({"role":"tool","tool_call_id":id,"content":result}));
        };
        exchange(
            &mut messages,
            "old-guide",
            "read_file",
            json!({"path":"docs/settings.md"}),
            "[docs/settings.md] (1 lines, 11 bytes)\n# Settings\n",
        );
        exchange(
            &mut messages,
            "rejected",
            "patch_file",
            json!({"path":"settings.py"}),
            "OK: unchanged 'settings.py'",
        );
        assert!(project(&packet(&messages), false)
            .get("documentation_closeout")
            .is_none());

        exchange(
            &mut messages,
            "parser-write",
            "patch_file",
            json!({"path":"settings.py"}),
            "OK: patched 'settings.py' (+0 lines, 12 total)",
        );
        let mut input = packet(&messages);
        input["task_obligations"]["required_diagnostic_read"] = json!({
            "path":"tests/test_settings.py","failed_check":"python3 -B -S -m unittest discover -s tests -v"
        });
        assert_eq!(
            project(&input, false)["documentation_closeout"],
            json!({
                "changed_artifact_path":"settings.py","change_call_id":"parser-write",
                "document_path":"docs/settings.md","current_read":"no_confirmed_current_read",
                "mandatory_prerequisite":{"read_file":{"path":"tests/test_settings.py"}},
                "post_edit_checks":["python3 -B -S -m unittest discover -s tests -v"],
                "more_post_edit_checks":0,"minimum_request_shortfall":1,
                "shortfall_if_document_anchor_requires_read":2
            })
        );
        assert!(task_outlook(&input).contains("Follow its mandatory prerequisite first"));
        input["work_budget"]["next_coder_turn"] = json!("report_only");
        assert!(project(&input, false)
            .get("documentation_closeout")
            .is_none());

        exchange(
            &mut messages,
            "current-guide",
            "read_file",
            json!({"path":"docs/settings.md"}),
            "[docs/settings.md] (1 lines, 11 bytes)\n# Settings\n",
        );
        let current = project(&packet(&messages), false);
        let closeout = &current["documentation_closeout"];
        assert_eq!(closeout["current_read"]["call_id"], "current-guide");
        assert_eq!(closeout["minimum_request_shortfall"], 0);
        assert!(closeout
            .get("shortfall_if_document_anchor_requires_read")
            .is_none());

        exchange(
            &mut messages,
            "guide-write",
            "patch_file",
            json!({"path":"docs/settings.md"}),
            "OK: patched 'docs/settings.md' (+1 lines, 2 total)",
        );
        assert!(project(&packet(&messages), false)
            .get("documentation_closeout")
            .is_none());
    }

    #[test]
    fn pending_artifact_reads_show_excerpt_extent_and_known_shortfall() {
        let task = json!({"version":1,"requirements":[{
            "id":"ship","description":"Update all three files and verify them.",
            "artifacts":[{"kind":"source","path":"large.txt"},{"kind":"source","path":"small.txt"},{"kind":"documentation","path":"guide.txt"}],
            "checks":[{"command":"check fixture"}]
        }]});
        let mut messages = vec![
            json!({"role":"user","content":format!("Update the fixtures.\n<task_requirements>\n{task}\n</task_requirements>")}),
        ];
        for (id, path, body) in [
            ("long", "large.txt", "abcdefghi\n".repeat(310)),
            ("short", "small.txt", "ab\n".to_owned()),
        ] {
            messages.push(json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":"read_file","arguments":json!({"path":path}).to_string()}}]}));
            messages.push(json!({"role":"tool","tool_call_id":id,"content":format!("[{path}] ({} lines, {} bytes)\n{body}",body.lines().count(),body.len())}));
        }
        let input = packet(&messages);
        let focused = project(&input, true);
        assert_eq!(focused["minimum_request_shortfall"], 2);
        assert_eq!(focused["minimum_coder_requests"], 5);
        assert!(focused_task_outlook(&input).contains("3 remaining slots against a minimum of 5"));
        assert_eq!(focused["pending_exact_check_count"], 1);
        let rows = &focused["pending_artifacts"]["items"];
        assert_eq!(rows[0]["current_read"]["call_id"], "long");
        assert_eq!(rows[0]["current_read"]["native_excerpt"], "partial_file");
        assert!(
            rows[0]["current_read"]["complete_lines"][1]
                .as_u64()
                .unwrap()
                < 310
        );
        assert_eq!(
            rows[1]["current_read"],
            json!({"call_id":"short","native_excerpt":"full_file","complete_lines":[1,1]})
        );
        assert_eq!(rows[2]["current_read"], "no_confirmed_current_read");
        let window = &focused["retained_source_window"];
        assert_eq!(window["call_id"], "long");
        assert_eq!(window["path"], "large.txt");
        let last_visible = rows[0]["current_read"]["complete_lines"][1]
            .as_u64()
            .unwrap();
        assert_eq!(
            rows[0]["current_read"]["coder_complete_lines"],
            json!([1, 310])
        );
        assert_eq!(
            window["coverage"]["observer_complete_lines"],
            json!([1, last_visible])
        );
        assert_eq!(
            window["quote"],
            json!({"lines":[last_visible+1,last_visible+16],"text":"abcdefghi\n".repeat(16)})
        );
        assert_eq!(project(&input, false)["retained_source_window"], *window);
        assert!(project(&input, false).get("pending_artifacts").is_none());
        messages.push(json!({"role":"tool","tool_call_id":"short","content":"[small.txt] (1 lines, 3 bytes)\nab\n"}));
        let duplicates = packet(&messages);
        assert_eq!(
            current_read(&duplicates, "small.txt"),
            "no_confirmed_current_read"
        );
    }

    #[test]
    fn freeform_read_window_requires_current_correlated_source_and_obeys_scope() {
        let body = "α\n".repeat(1800);
        let path = "items.txt";
        let mut messages = vec![
            json!({"role":"user","content":"Investigate the exported items."}),
            json!({"role":"assistant","tool_calls":[{"id":"read","function":{"name":"read_file","arguments":json!({"path":path}).to_string()}}]}),
            json!({"role":"tool","tool_call_id":"read","content":format!("[{path}] (1800 lines, {} bytes)\n{body}",body.len())}),
        ];
        let input = packet(&messages);
        assert_eq!(
            project(&input, false)["retained_source_window"]["path"],
            path
        );
        let evidence = evidence_packet::project(&messages, None);
        let mut scoped = json!({"execution_evidence":evidence,"task_obligations":{"task_requirements":{"declared":true,"pending_artifact_paths":["another.txt"]}}});
        attach_read_window(&mut scoped, &evidence);
        assert!(scoped["execution_evidence"]
            .get("retained_source_window")
            .is_none());
        let mut later = messages.clone();
        let narrow = json!({"path":path,"start_line":1,"end_line":1});
        later.extend([
            json!({"role":"assistant","tool_calls":[{"id":"narrow","function":{"name":"read_file","arguments":narrow.to_string()}}]}),
            json!({"role":"tool","tool_call_id":"narrow","content":format!("[{path}] (1800 lines, {} bytes) [range: lines 1-1; partial file]\nα\n",body.len())}),
        ]);
        let later = packet(&later);
        assert_eq!(current_read(&later, path)["call_id"], "narrow");
        let earlier_window = &later["execution_evidence"]["retained_source_window"];
        assert_eq!(earlier_window["call_id"], "read");
        assert_eq!(
            earlier_window["coverage"]["coder_complete_lines"],
            json!([1, 1800])
        );
        let earlier = messages.clone();
        messages.push(messages.last().unwrap().clone());
        assert!(project(&packet(&messages), false)
            .get("retained_source_window")
            .is_none());
        let mut stale = earlier;
        stale.push(
            json!({"role":"user","origin":"runtime","content":"[implied_exec]\nran a command"}),
        );
        assert!(project(&packet(&stale), false)
            .get("retained_source_window")
            .is_none());
    }

    #[test]
    fn native_eof_extent_comes_from_the_full_result_at_the_observer_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows");
        let args = json!({"path":"rows","start_line":2,"end_line":2});
        let receipt = |args: &Value, result: &str| {
            let messages = [
                json!({"role":"user","content":"Inspect the rows."}),
                json!({"role":"assistant","tool_calls":[{"id":"read","function":{"name":"read_file","arguments":args.to_string()}}]}),
                json!({"role":"tool","tool_call_id":"read","content":result}),
                json!({"role":"assistant","tool_calls":[{"id":"later","function":{"name":"read_file","arguments":r#"{"path":"other"}"#}}]}),
                json!({"role":"tool","tool_call_id":"later","content":"[other] (1 lines, 1 bytes)\nx"}),
            ];
            current_read(&packet(&messages), args["path"].as_str().unwrap())
        };
        let native_read = || {
            let (output, failed) = read_range::execute_args(&args, dir.path().to_str());
            assert!(!failed);
            output
        };
        std::fs::write(&path, format!("first\n{}", "界".repeat(9000))).unwrap();
        assert_eq!(
            receipt(&args, &native_read()),
            json!({"call_id":"read","native_excerpt":"partial_file","complete_lines":null,"coder_complete_lines":null})
        );

        let header_len = "[rows] (2 lines, 0000 bytes) [range: lines 2-2; partial file]\n".len();
        std::fs::write(
            &path,
            format!(
                "first\n{}",
                "x".repeat(ACTION_RESULT_CHAR_LIMIT - header_len)
            ),
        )
        .unwrap();
        let exact = native_read();
        assert_eq!(exact.chars().count(), ACTION_RESULT_CHAR_LIMIT);
        assert_eq!(
            receipt(&args, &exact),
            json!({"call_id":"read","native_excerpt":"bounded_read","complete_lines":[2,2]})
        );
        assert_eq!(
            receipt(&args, &format!("{exact}\nmalformed extra line")),
            "no_confirmed_current_read"
        );

        let json_path = "rows.json";
        let json_body = json!({"items":[],"label":"z".repeat(2070)}).to_string();
        std::fs::write(dir.path().join(json_path), &json_body).unwrap();
        let json_args = json!({"path":json_path});
        let (with_guidance, failed) = read_range::execute_args(&json_args, dir.path().to_str());
        assert!(!failed && with_guidance.chars().count() > ACTION_RESULT_CHAR_LIMIT);
        assert!(with_guidance
            .chars()
            .take(ACTION_RESULT_CHAR_LIMIT)
            .collect::<String>()
            .contains(&json_body));
        assert_eq!(
            receipt(&json_args, &with_guidance),
            json!({"call_id":"read","native_excerpt":"full_file","complete_lines":[1,1]})
        );

        let cache_header = "[rows] (1 lines, 0000 bytes)";
        let cache_headers =
            format!("{cache_header} [⚡ cached — unchanged since last read]\n{cache_header}\n");
        let body = "界".repeat(ACTION_RESULT_CHAR_LIMIT - cache_headers.chars().count());
        let cached_at_limit = format!(
            "{}{body}",
            cache_headers.replace("0000", &body.len().to_string())
        );
        assert_eq!(cached_at_limit.chars().count(), ACTION_RESULT_CHAR_LIMIT);
        assert_eq!(
            receipt(&json!({"path":"rows"}), &cached_at_limit),
            json!({"call_id":"read","native_excerpt":"full_file","complete_lines":[1,1]})
        );
        let cached = "[rows] (1 lines, 2 bytes) [⚡ cached — unchanged since last read]\n[rows] (1 lines, 2 bytes)\nx\n";
        assert_eq!(
            receipt(&json!({"path":"rows"}), cached),
            json!({"call_id":"read","native_excerpt":"full_file","complete_lines":[1,1]})
        );
    }

    #[test]
    fn prose_criteria_stay_separate_from_proof_and_missing_history_stays_unknown() {
        let messages = vec![
            json!({"role":"user","content":"Describe how the reader handles a missing input."}),
        ];
        let mut native = packet(&messages);
        native["task_obligations"]["acceptance_criteria"] = json!([
            {"criterion":"Cover retry behavior"},{"criterion":"Explain inputs"},{"criterion":"Explain outputs"},{"criterion":"Explain recovery"}]);
        native["task_obligations"]["explicit_edit_paths"] = json!(["permission-only.txt"]);
        let view = project(&native, false);
        assert_eq!(view["scope"], "human_prose");
        assert_eq!(view["admitted_plan_criteria"]["omitted"], 1);
        assert_eq!(view["pending_exact_check_count"], 0);
        assert!(view["minimum_request_shortfall"].is_null());
        assert!(!view.to_string().contains("permission-only.txt"));
        let mut absent = packet(&[]);
        absent["task_summary"] = json!("Claims from a display");
        assert_eq!(project(&absent, true), json!({"scope":"unknown"}));
    }
}
