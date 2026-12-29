//! Compare a concrete action with current native read receipts. This does not run tools.
use crate::file_tools::{
    edit_preview, json_patch,
    read_range::{self, ObservedSource, ReadRequest},
};
use crate::tui::{
    agent::{
        current_evidence::Freshness,
        evidence_packet::{self, ActionEvidence, ExecutionPacket},
        task_obligations::TaskObligations,
    },
    suggestion,
};
use crate::work_budget::PatchPreview;
use serde_json::{json, Value};
use std::collections::HashMap;

struct Reads<'a> {
    windows: Vec<(&'a ActionEvidence, ObservedSource<'a>)>,
    total: usize,
    file_bytes: usize,
}

impl<'a> Reads<'a> {
    fn for_path(
        messages: &'a [Value],
        evidence: &'a ExecutionPacket,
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
                let source =
                    read_range::observed_source(&a.arguments, results.get(a.call_id.as_str())?)?;
                Some((a, source))
            })
            .collect();
        let first = &windows.first()?.1;
        let total = first.lines.file_lines;
        let file_bytes = first.file_bytes;
        windows
            .iter()
            .all(|(_, w)| w.lines.file_lines == total && w.file_bytes == file_bytes)
            .then_some(Self {
                windows,
                total,
                file_bytes,
            })
    }

    /// Inclusive gaps in a proposed read, clipped to the measured file length.
    fn gaps(&self, start: usize, end: usize) -> Vec<[usize; 2]> {
        let end = end.min(self.total);
        let mut covered: Vec<_> = self
            .windows
            .iter()
            .filter_map(|(_, w)| w.lines.complete_lines)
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

    /// Assemble an in-memory preview from consistent complete lines. The
    /// actual edit still checks the file at execution time.
    fn joined_source(&self) -> Option<String> {
        // Bound indexing and allocation even if a receipt reports a huge file.
        if self.windows.len() < 2
            || self.file_bytes > 64 * 1024
            || self.total > self.file_bytes
            || self.total == 0
        {
            return None;
        }
        let mut lines = vec![None; self.total];
        for (_, window) in &self.windows {
            let Some([start, end]) = window.lines.complete_lines else {
                continue;
            };
            let slots = lines.get_mut(start - 1..end)?;
            for (slot, text) in slots.iter_mut().zip(window.body.split_inclusive('\n')) {
                if slot.is_some_and(|prior| prior != text) {
                    return None;
                }
                *slot = Some(text);
            }
        }
        let body = lines.into_iter().collect::<Option<String>>()?;
        (body.len() == self.file_bytes).then_some(body)
    }

    fn follow_up(&self, earlier_id: &str, quoted_through: usize) -> Option<Value> {
        let (earlier, source) = self.windows.iter().find(|(a, _)| a.call_id == earlier_id)?;
        let [_, earlier_end] = source.lines.complete_lines?;
        // Use the latest validated native read after the source quote. It
        // must contribute a previously unseen line from the same artifact.
        let (later, latest) = self.windows.iter().max_by_key(|(a, _)| a.result_step)?;
        let [start, end] = latest.lines.complete_lines?;
        if later.result_step <= earlier.result_step || end <= earlier_end {
            return None;
        }
        let after_quote = quoted_through.checked_add(1)?;
        let continuation = complete_quote(source, after_quote);
        let latest_quote = complete_quote(latest, start.max(earlier_end + 1));
        let gaps = self.gaps(1, self.total);
        Some(json!({
            "call_id":later.call_id,
            "complete_lines_returned":[start,end],
            "latest_quote":latest_quote,
            "earlier_continuation":continuation,
            "unobserved_line_ranges_left":gaps.iter().take(4).collect::<Vec<_>>(),
            "more_gaps":gaps.len().saturating_sub(4)
        }))
    }

    fn patch_fit(&self, tool: &str, args: &Value, path: &str) -> &'static str {
        let full = self.windows.iter().map(|(_, w)| w).find(|w| {
            !w.lines.truncated
                && (self.total == 0 || w.lines.complete_lines == Some([1, self.total]))
        });
        let joined = full.is_none().then(|| self.joined_source()).flatten();
        if let Some(body) = full.map(|w| w.body).or(joined.as_deref()) {
            let changes = if tool == "patch_file" {
                json_patch::prepare(path, body, args).ok()
            } else {
                args["diff"]
                    .as_str()
                    .and_then(|d| edit_preview::diff(path, body, d).ok())
                    .and_then(|(after, status)| (!status.contains("\n⚠")).then_some(after))
            };
            return match changes {
                Some(after) if after == body => "unchanged_on_full_read",
                Some(_)
                    if tool == "patch_file"
                        && args["search"]
                            .as_str()
                            .is_some_and(|old| !body.contains(old)) =>
                {
                    "preview_matches_only_after_whitespace_normalization"
                }
                Some(_) if joined.is_some() => "preview_changes_joined_reads",
                Some(_) => "preview_changes_full_read",
                None if joined.is_some() => "joined_reads_do_not_confirm_complete_edit",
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
        if self.windows.iter().any(|(_, w)| w.body.contains(&old)) {
            "old_text_seen_in_partial_read_global_uniqueness_unknown"
        } else {
            "old_text_unconfirmed_in_retained_windows"
        }
    }
}

fn complete_quote(source: &ObservedSource<'_>, start: usize) -> Option<Value> {
    let [first, last] = source.lines.complete_lines?;
    if !(first..=last).contains(&start) {
        return None;
    }
    let mut text = String::new();
    let mut count = 0;
    for line in source
        .body
        .split_inclusive('\n')
        .skip(start - first)
        .take((last - start + 1).min(20))
    {
        if text.len() + line.len() > 1300 {
            break;
        }
        text.push_str(line);
        count += 1;
    }
    (count > 0).then(|| json!({"lines":[start,start + count - 1],"text":text}))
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

pub(super) struct Preflight {
    pub hint: String,
    pub patch_preview: Option<PatchPreview>,
}

/// Attach only facts derived from the admitted offer. Later Coder drafts have no receipt yet.
pub(super) fn coder_hint(
    env: &suggestion::ObserverSuggestionEnvelope,
    messages: &[Value],
    test: Option<&str>,
    root: Option<&str>,
    delivery: Option<(&TaskObligations, usize)>,
) -> Option<Preflight> {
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
        "read_file" if comparison["requested_lines_without_complete_receipt_count"] == 0
            && comparison["required_diagnostic_read_pending"] != true =>
            "The requested interval is already covered by retained native reads. Reuse those bytes for the next decision. Read again only for a concrete need for fresh evidence.",
        "read_file" => "Honor required observations first. For an optional read, name the finding that would change your edit and where the proposed interval could reveal it. Reuse current bytes if they already explain the failure. If the decision needs only new lines, request just that window.",
        _ => "Check the actual replacement against the old text. For a diff include every context line.",
    };
    // Reuse the existing native preview, without interpreting a fragment as
    // the full file or rewarding a replacement picked by the runtime.
    let patch_preview = match comparison["patch_fit"].as_str() {
        _ if env.runtime_replaced_proposal.is_some() || invalid_replay => None,
        Some("preview_changes_full_read" | "preview_changes_joined_reads") => {
            Some(PatchPreview::Changes)
        }
        Some("unchanged_on_full_read") => Some(PatchPreview::Unchanged),
        Some(
            "full_read_does_not_confirm_complete_edit"
            | "joined_reads_do_not_confirm_complete_edit",
        ) => Some(PatchPreview::Mismatch),
        _ => None,
    };
    let hint = format!("\n[Before choosing the Observer action]\n{comparison} {guidance} Accept to select the offered action, or override to send your grounded alternative.");
    Some(Preflight {
        hint,
        patch_preview,
    })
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
        let follow_up = window["call_id"]
            .as_str()
            .zip(window["quote"]["lines"][1].as_u64())
            .and_then(|(id, through)| reads.follow_up(id, usize::try_from(through).ok()?));
        let failure =
            root.and_then(|root| evidence_packet::retained_check_failure(evidence, messages, root));
        let window = &mut packet["execution_evidence"]["retained_source_window"];
        if let Some(follow_up) = follow_up {
            window["follow_up_read"] = follow_up;
        }
        if let Some(failure) = failure {
            window["current_check_failure"] = failure;
        }
        window["coder_read_gaps"] = data;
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
    fn later_native_read_keeps_the_earlier_quote_and_enables_a_joined_preview() {
        let mut messages = vec![json!({"role":"user","content":"Repair sample.txt."})];
        read(&mut messages, "first", 1, 4, "a\nb\nc\nd\n");
        read(&mut messages, "later", 4, 6, "d\ne\nf\n");
        let evidence = evidence_packet::project(&messages, None);
        let reads = Reads::for_path(&messages, &evidence, "sample.txt", None).unwrap();
        assert_eq!(reads.joined_source().as_deref(), Some("a\nb\nc\nd\ne\nf\n"));
        let comparison = reads.follow_up("first", 2).unwrap();
        assert_eq!(comparison["unobserved_line_ranges_left"], json!([]));
        assert_eq!(
            comparison["earlier_continuation"],
            json!({"lines":[3,4],"text":"c\nd\n"})
        );
        assert_eq!(
            comparison["latest_quote"],
            json!({"lines":[5,6],"text":"e\nf\n"})
        );
        let args = json!({"path":"sample.txt","search":"c\nd\ne\n","replace":"c\nD\nE\n"});
        assert_eq!(
            reads.patch_fit("patch_file", &args, "sample.txt"),
            "preview_changes_joined_reads"
        );

        // Conflicting native bytes across an overlap cannot prove a whole file.
        messages.last_mut().unwrap()["content"] =
            json!("[sample.txt] (6 lines, 12 bytes) [range: lines 4-6; partial file]\nD\ne\nf\n");
        let evidence = evidence_packet::project(&messages, None);
        let reads = Reads::for_path(&messages, &evidence, "sample.txt", None).unwrap();
        assert!(reads.joined_source().is_none());
        assert_eq!(
            reads.patch_fit("patch_file", &args, "sample.txt"),
            "old_text_unconfirmed_in_retained_windows"
        );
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
