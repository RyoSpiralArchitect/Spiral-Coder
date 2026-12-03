//! Relate pending deliverables to retained read receipts and the known request floor.
use crate::file_tools::read_range;
use crate::tui::agent::evidence_packet::result_reaches_excerpt_limit;
use serde_json::{json, Value};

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
        Some(json!({"call_id":id, "native_excerpt":extent, "complete_lines":complete_lines}))
    });
    receipt.unwrap_or_else(|| json!("no_confirmed_current_read"))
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
        "pending_exact_check_count":pending, "coder_requests_left":slots,
        "minimum_request_shortfall":floor.zip(slots).map(|(needed, available)| needed.saturating_sub(available)),
    });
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

pub(crate) fn task_outlook(packet: &Value) -> String {
    format!("[Task outlook]\n{}\n", project(packet, false))
}

/// Focused test review omits the full route's artifact inventory.
pub(crate) fn focused_task_outlook(packet: &Value) -> String {
    format!("[Task outlook]\n{}\n", project(packet, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::agent::evidence_packet::ACTION_RESULT_CHAR_LIMIT;
    use crate::tui::agent::{evidence_packet, task_obligations};

    fn packet(messages: &[Value]) -> Value {
        json!({"task_obligations":task_obligations::project(messages,None),
            "execution_evidence":evidence_packet::project(messages,None),
            "work_budget":{"next_coder_requests":3}})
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
        assert!(project(&input, false).get("pending_artifacts").is_none());
        messages.push(json!({"role":"tool","tool_call_id":"short","content":"[small.txt] (1 lines, 3 bytes)\nab\n"}));
        let duplicates = packet(&messages);
        assert_eq!(
            current_read(&duplicates, "small.txt"),
            "no_confirmed_current_read"
        );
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
            json!({"call_id":"read","native_excerpt":"partial_file","complete_lines":null})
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
