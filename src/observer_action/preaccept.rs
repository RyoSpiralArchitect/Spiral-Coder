//! Compare a concrete action with current native read receipts. This does not run tools.
use crate::file_tools::{
    edit_preview, json_patch,
    read_range::{self, ObservedSource, ReadRequest},
};
use crate::tui::{
    agent::{
        current_evidence::Freshness,
        evidence_packet::{self, ExecutionPacket},
        task_obligations::TaskObligations,
    },
    suggestion,
};
use serde_json::{json, Value};
use std::collections::HashMap;

struct Reads<'a> {
    windows: Vec<ObservedSource<'a>>,
    total: usize,
}

impl<'a> Reads<'a> {
    fn for_path(
        messages: &'a [Value],
        evidence: &ExecutionPacket,
        path: &str,
        root: Option<&str>,
    ) -> Option<Self> {
        let path = crate::task_scope::relative_path(path, root)?;
        let results: HashMap<_, _> = crate::task_origin::current_task_messages(messages)
            .iter()
            .filter(|m| m["role"] == "tool")
            .filter_map(|m| Some((m["tool_call_id"].as_str()?, m["content"].as_str()?)))
            .collect();
        let windows: Vec<_> = evidence
            .actions
            .iter()
            .filter(|a| {
                a.tool == "read_file"
                    && a.freshness == Freshness::Current
                    && a.executed == Some(true)
                    && a.succeeded != Some(false)
                    && a.arguments["path"]
                        .as_str()
                        .and_then(|p| crate::task_scope::relative_path(p, root))
                        .as_ref()
                        == Some(&path)
            })
            .filter_map(|a| {
                read_range::observed_source(&a.arguments, results.get(a.call_id.as_str())?)
            })
            .collect();
        let total = windows.first()?.lines.file_lines;
        windows
            .iter()
            .all(|w| w.lines.file_lines == total)
            .then_some(Self { windows, total })
    }

    /// Inclusive gaps in a proposed read, clipped to the measured file length.
    fn gaps(&self, start: usize, end: usize) -> Vec<[usize; 2]> {
        let end = end.min(self.total);
        let mut covered: Vec<_> = self
            .windows
            .iter()
            .filter_map(|w| w.lines.complete_lines)
            .collect();
        covered.sort_unstable();
        let mut next = start;
        let mut gaps = Vec::new();
        for [first, last] in covered {
            if first > end {
                break;
            }
            if first > next {
                gaps.push([next, first - 1]);
            }
            next = next.max(last.saturating_add(1));
            if next > end {
                return gaps;
            }
        }
        if next <= end {
            gaps.push([next, end]);
        }
        gaps
    }

    fn patch_fit(&self, tool: &str, args: &Value, path: &str) -> &'static str {
        if let Some(full) = self.windows.iter().find(|w| {
            !w.lines.truncated
                && (self.total == 0 || w.lines.complete_lines == Some([1, self.total]))
        }) {
            let changes = if tool == "patch_file" {
                json_patch::prepare(path, full.body, args).ok()
            } else {
                args["diff"]
                    .as_str()
                    .and_then(|d| edit_preview::diff(path, full.body, d).ok())
                    .and_then(|(after, status)| (!status.contains("\n⚠")).then_some(after))
            };
            return match changes {
                Some(after) if after == full.body => "unchanged_on_full_read",
                Some(_)
                    if tool == "patch_file"
                        && args["search"]
                            .as_str()
                            .is_some_and(|old| !full.body.contains(old)) =>
                {
                    "preview_matches_only_after_whitespace_normalization"
                }
                Some(_) => "preview_changes_full_read",
                None => "full_read_does_not_confirm_complete_edit",
            };
        }
        let old = match tool {
            "apply_diff" => args["diff"]
                .as_str()
                .and_then(edit_preview::first_old_block),
            _ => args["search"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        };
        let Some(old) = old else {
            return "partial_read_cannot_validate_structured_edit";
        };
        if self.windows.iter().any(|w| w.body.contains(&old)) {
            "old_text_seen_in_partial_read_global_uniqueness_unknown"
        } else {
            "old_text_unconfirmed_in_retained_windows"
        }
    }
}

fn assess(
    reads: &Reads<'_>,
    tool: &str,
    args: &Value,
    path: &str,
    delivery: Option<(&TaskObligations, usize)>,
) -> Option<Value> {
    match tool {
        "read_file" => {
            let req: ReadRequest = serde_json::from_value(args.clone()).ok()?;
            let (first, last) = if req.is_range() {
                req.bounds().ok()?
            } else {
                (1, reads.total)
            };
            let last = last.min(reads.total);
            let gaps = reads.gaps(first, last);
            let requested = last.checked_sub(first).map_or(0, |span| span + 1);
            let unobserved: usize = gaps.iter().map(|[a, b]| b - a + 1).sum();
            let mut assessment = json!({
                "file_lines": reads.total,
                "requested_lines_without_complete_receipt": gaps.iter().take(4).collect::<Vec<_>>(),
                "more_gaps": gaps.len().saturating_sub(4),
                "requested_complete_lines_already_read": requested - unobserved,
                "requested_lines_without_complete_receipt_count": unobserved,
            });
            if let Some((work, remaining)) = delivery {
                if let Some(floor) = &work.minimum_delivery {
                    let after_read = remaining.saturating_sub(1);
                    assessment["delivery_if_read_first"] = json!({
                        "minimum_request_shortfall": floor.minimum_coder_requests.saturating_sub(after_read),
                        "minimum_artifact_edits_deferred": floor.artifact_edits.saturating_sub(after_read.saturating_sub(floor.authored_reports)),
                    });
                }
                if work.required_diagnostic_read.is_some() {
                    assessment["required_diagnostic_read_pending"] = json!(true);
                }
            }
            Some(assessment)
        }
        "patch_file" | "apply_diff" => Some(json!({"patch_fit":reads.patch_fit(tool,args,path)})),
        _ => None,
    }
}

/// Attach only facts derived from the admitted offer. Later Coder drafts have no receipt yet.
pub(super) fn coder_hint(
    env: &suggestion::ObserverSuggestionEnvelope,
    messages: &[Value],
    test: Option<&str>,
    root: Option<&str>,
    delivery: Option<(&TaskObligations, usize)>,
) -> Option<String> {
    let primary = suggestion::primary_suggestion(env)?;
    let tool = primary.suggested_tool.as_deref()?;
    if !matches!(tool, "read_file" | "patch_file" | "apply_diff") {
        return None;
    }
    let args = &primary.suggested_args;
    let path = args["path"].as_str()?;
    let evidence = evidence_packet::project(messages, test);
    let retained = Reads::for_path(messages, &evidence, path, root)
        .and_then(|reads| assess(&reads, tool, args, path, delivery));
    let replay = (tool == "patch_file")
        .then(|| crate::tui_replay::case_append_preflight(path, args))
        .flatten();
    if retained.is_none() && replay.is_none() {
        return None;
    }
    let mut comparison = retained.unwrap_or_else(|| json!({}));
    let invalid_replay = replay
        .as_ref()
        .is_some_and(|r| r["status"] == "invalid_case_input");
    if let Some(replay) = replay {
        comparison["tui_replay_case_preflight"] = replay;
    }
    let guidance = match tool {
        _ if invalid_replay => "The proposed replay case cannot run as supplied. Override with a case that fixes the reported detail. Use the target shape from a working case when fixing target selection.",
        "read_file" => "Honor required observations first. For an optional read, name the finding that would change your edit and where the proposed interval could reveal it. Reuse current bytes if they already explain the failure. If the decision needs only new lines, request just that window.",
        _ => "Check the actual replacement against the old text. For a diff include every context line.",
    };
    Some(format!("\n[Before choosing the Observer action]\n{comparison} {guidance} Accept to select the offered action, or override to send your grounded alternative."))
}

pub(crate) fn observer_packet(packet: &mut Value, messages: &[Value], evidence: &ExecutionPacket) {
    let window = &packet["execution_evidence"]["retained_source_window"];
    let root = packet["tool_root"].as_str();
    if let Some((path, reads)) = window["path"]
        .as_str()
        .and_then(|p| Some((p, Reads::for_path(messages, evidence, p, root)?)))
    {
        let gaps = reads.gaps(1, reads.total);
        let data = json!({"path":path,"file_lines":reads.total,"lines_without_complete_coder_receipt":gaps.iter().take(4).collect::<Vec<_>>(),"more_gaps":gaps.len().saturating_sub(4)});
        if let Some(failure) =
            root.and_then(|root| evidence_packet::retained_check_failure(evidence, messages, root))
        {
            packet["execution_evidence"]["retained_source_window"]["current_check_failure"] =
                failure;
        }
        packet["execution_evidence"]["retained_source_window"]["coder_read_gaps"] = data;
    }
    // A failed or blocked native edit can provide an actual candidate before the next Observer reply.
    if let Some(action) = evidence
        .actions
        .iter()
        .rev()
        .find(|a| matches!(a.tool.as_str(), "patch_file" | "apply_diff"))
    {
        if action.succeeded == Some(false)
            && action.executed == Some(true)
            && action.freshness == Freshness::Current
        {
            let root = packet["tool_root"].as_str();
            if let Some((path, reads)) = action.arguments["path"]
                .as_str()
                .and_then(|p| Some((p, Reads::for_path(messages, evidence, p, root)?)))
            {
                packet["execution_evidence"]["last_edit_comparison"] = json!({"path":path,"tool":action.tool,"call_id":action.call_id,"patch_fit":reads.patch_fit(&action.tool,&action.arguments,path)});
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(rows: &mut Vec<Value>, id: &str, first: usize, last: usize, body: &str) {
        let path = "sample.txt";
        let args = json!({"path":path,"start_line":first,"end_line":last});
        rows.push(json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":"read_file","arguments":args.to_string()}}]}));
        let header = if (first, last) == (1, 6) {
            String::new()
        } else {
            format!(" [range: lines {first}-{last}; partial file]")
        };
        rows.push(json!({"role":"tool","tool_call_id":id,"content":format!("[{path}] (6 lines, 12 bytes){header}\n{body}")}));
    }

    #[test]
    fn distinguishes_missing_lines_and_validates_literal_patch_against_native_bytes() {
        let mut rows =
            vec![json!({"role":"user","content":"Change sample.txt and run the check."})];
        read(&mut rows, "r1", 1, 3, "a\nb\nc\n");
        read(&mut rows, "r2", 3, 4, "c\nd\n");
        let evidence = evidence_packet::project(&rows, None);
        let reads = Reads::for_path(&rows, &evidence, "sample.txt", None).unwrap();
        assert_eq!(reads.gaps(2, 6), vec![[5, 6]]);
        let mut work = crate::tui::agent::task_obligations::project(&rows, None);
        work.minimum_delivery = Some(
            crate::tui::agent::task_obligations::project(
                &[json!({"role":"user","content":concat!(
                    "Repair and document the parser.\n<task_requirements>\n",
                    r#"{"version":1,"requirements":[{"id":"parser","description":"Repair parser","artifacts":[{"path":"sample.txt","kind":"source"},{"path":"guide.md","kind":"documentation"}],"checks":[{"command":"test parser"}]}]}"#,
                    "\n</task_requirements>"
                )})],
                None,
            )
            .minimum_delivery
            .unwrap(),
        );
        assert_eq!(
            assess(
                &reads,
                "read_file",
                &json!({"path":"sample.txt","start_line":2,"end_line":10}),
                "sample.txt",
                Some((&work, 3)),
            ),
            Some(json!({
                "file_lines":6,"requested_complete_lines_already_read":3,
                "requested_lines_without_complete_receipt_count":2,
                "requested_lines_without_complete_receipt":[[5,6]],"more_gaps":0,
                "delivery_if_read_first":{"minimum_request_shortfall":2,"minimum_artifact_edits_deferred":1}
            }))
        );
        let clean = json!({"path":"sample.txt","diff":"@@\n b\n-c\n+C"});
        let unclean = json!({"path":"sample.txt","diff":"@@\n b\n-c\n+C\n***"});
        assert_eq!(
            reads.patch_fit("apply_diff", &clean, "sample.txt"),
            "old_text_seen_in_partial_read_global_uniqueness_unknown"
        );
        assert_eq!(
            reads.patch_fit("apply_diff", &unclean, "sample.txt"),
            "old_text_unconfirmed_in_retained_windows"
        );
        read(&mut rows, "full", 1, 6, "a\nb\nc\nd\ne\nf\n");
        let evidence = evidence_packet::project(&rows, None);
        let full = Reads::for_path(&rows, &evidence, "sample.txt", None).unwrap();
        assert!(full.gaps(1, 6).is_empty());
        assert_eq!(
            full.patch_fit("apply_diff", &unclean, "sample.txt"),
            "full_read_does_not_confirm_complete_edit"
        );
        assert_eq!(
            full.patch_fit("apply_diff", &clean, "sample.txt"),
            "preview_changes_full_read"
        );
        // Duplicate binding cannot certify any of the bytes carried by that call.
        let mut duplicate = rows[..3].to_vec();
        duplicate.push(duplicate[2].clone());
        let evidence = evidence_packet::project(&duplicate, None);
        assert!(Reads::for_path(&duplicate, &evidence, "sample.txt", None).is_none());
    }
}
