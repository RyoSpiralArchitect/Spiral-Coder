//! Compare a concrete action with current native read receipts. This does not run tools.
use crate::file_tools::{
    edit_preview, json_patch,
    read_range::{self, ObservedSource, ReadRequest},
};
use crate::tui::{
    agent::{
        current_evidence::Freshness,
        evidence_packet::{self, ExecutionPacket},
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

fn assess(reads: &Reads<'_>, tool: &str, args: &Value, path: &str) -> Option<Value> {
    match tool {
        "read_file" => {
            let req: ReadRequest = serde_json::from_value(args.clone()).ok()?;
            let (first, last) = if req.is_range() {
                req.bounds().ok()?
            } else {
                (1, reads.total)
            };
            let gaps = reads.gaps(first, last);
            Some(
                json!({"file_lines":reads.total,"requested_lines_without_complete_receipt":gaps.iter().take(4).collect::<Vec<_>>(),"more_gaps":gaps.len().saturating_sub(4)}),
            )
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
) -> Option<String> {
    let primary = suggestion::primary_suggestion(env)?;
    let tool = primary.suggested_tool.as_deref()?;
    if !matches!(tool, "read_file" | "patch_file" | "apply_diff") {
        return None;
    }
    let args = &primary.suggested_args;
    let path = args["path"].as_str()?;
    let evidence = evidence_packet::project(messages, test);
    let reads = Reads::for_path(messages, &evidence, path, root)?;
    let comparison = assess(&reads, tool, args, path)?;
    Some(format!("\n[Before choosing the Observer action]\n{comparison} Compare the new fact a read could reveal with the old text of the edit you would actually send. For a diff include every context line. Accept to select the offered action, or override to send your grounded alternative."))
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
