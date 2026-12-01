//! Reuse a retained full read only after comparing it with the current file.
//! This creates no tool receipt and cannot recover pruned or truncated context.
use serde_json::Value;
use std::collections::HashMap;

pub(super) fn matching_snapshot(
    messages: &[Value],
    path: &str,
    base: Option<&str>,
) -> Option<String> {
    let base = base?;
    let root = std::path::Path::new(base).canonicalize().ok()?;
    let target = crate::file_tools::resolve_safe_path(path, Some(base))
        .ok()?
        .canonicalize()
        .ok()?;
    if !target.starts_with(&root) {
        return None;
    }
    let mut pending = HashMap::new();
    let mut retained = None;
    for message in crate::task_origin::current_task_messages(messages) {
        if message["role"] == "assistant" {
            for call in message["tool_calls"].as_array().into_iter().flatten() {
                let Some(id) = call["id"].as_str() else {
                    continue;
                };
                if call["function"]["name"] != "read_file" {
                    continue;
                }
                let Some(args) = call["function"]["arguments"]
                    .as_str()
                    .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                else {
                    continue;
                };
                let Some(read_path) = args["path"].as_str() else {
                    continue;
                };
                let resolved = crate::file_tools::resolve_safe_path(read_path, Some(base))
                    .ok()
                    .and_then(|path| path.canonicalize().ok());
                if resolved.as_ref() == Some(&target) {
                    pending.insert(id, read_path.to_string());
                }
            }
        } else if message["role"] == "tool" {
            let Some(read_path) = message["tool_call_id"]
                .as_str()
                .and_then(|id| pending.remove(id))
            else {
                continue;
            };
            // A later failed or pruned read invalidates the older snapshot too.
            retained = message["content"].as_str().map(|text| (read_path, text));
        }
    }
    let (read_path, retained) = retained?;
    let (fresh, error) = crate::file_tools::tool_read_file(&read_path, Some(base));
    if error || fresh.contains("\n[…truncated — ") {
        return None;
    }
    let cached_prefix = format!(
        "{} [⚡ cached — unchanged since last read]\n",
        fresh.lines().next().unwrap_or("")
    );
    let retained = retained.strip_prefix(&cached_prefix).unwrap_or(retained);
    (retained == fresh).then_some(fresh)
}

/// Recompute only a recorded native file edit against a complete prior
/// revision. Tool hashes are diagnostic fingerprints, not verification proof.
pub(super) fn reconstruct_edit(
    tool: &str,
    path: &str,
    args: &Value,
    before: &str,
    rendered_read_hash: Option<u64>,
    result: &str,
) -> Option<String> {
    use super::verification::{fmt_hash, hash_text};
    let mut fingerprints = result
        .lines()
        .filter_map(|line| line.strip_prefix("[hash] "));
    let recorded = fingerprints.next()?;
    if fingerprints.next().is_some() {
        return None;
    }
    let (before_hash, after_hash) = recorded.strip_prefix("before=")?.split_once(" after=")?;
    // The file tool's approval cache can hold a complete native read rendering
    // rather than bare contents. Compare only the rendering we actually observed.
    if before_hash != fmt_hash(hash_text(before))
        && rendered_read_hash.is_none_or(|hash| before_hash != fmt_hash(hash))
    {
        return None;
    }
    let header = result.lines().next()?;
    let after = if tool == "patch_file" {
        if !header.starts_with(&format!("OK: patched '{path}' (")) {
            return None;
        }
        crate::file_tools::json_patch::prepare(path, before, args).ok()?
    } else if tool == "write_file" {
        let after = args["content"].as_str()?;
        if header
            != format!(
                "OK: wrote '{path}' ({} lines, {} bytes)",
                after.lines().count(),
                after.len()
            )
        {
            return None;
        }
        after.to_owned()
    } else if tool == "apply_diff" {
        let (after, report) =
            crate::file_tools::edit_preview::diff(path, before, args["diff"].as_str()?).ok()?;
        if report.lines().next() != Some(header) {
            return None;
        }
        after
    } else {
        return None;
    };
    (after_hash == fmt_hash(hash_text(&after)) && before != after).then_some(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn history(base: &str, path: &str) -> Vec<Value> {
        let (text, error) = crate::file_tools::tool_read_file(path, Some(base));
        assert!(!error);
        vec![
            json!({"role":"user","content":"Repair the source file."}),
            json!({"role":"assistant","tool_calls":[{"id":"read","function":{
                "name":"read_file","arguments":json!({"path":path}).to_string()
            }}]}),
            json!({"role":"tool","tool_call_id":"read","content":text}),
            crate::task_origin::user_message(
                "Continue",
                crate::task_origin::MessageOrigin::Runtime,
            ),
        ]
    }

    #[test]
    fn continuation_reuses_only_identical_full_native_context() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_str().unwrap();
        let source = dir.path().join("greet.py");
        std::fs::write(&source, "print('old')\n").unwrap();
        let mut messages = history(base, "./greet.py");
        let snapshot = matching_snapshot(&messages, "greet.py", Some(base)).unwrap();
        assert_eq!(snapshot, messages[2]["content"]);
        messages[2]["content"] = json!(format!(
            "{} [⚡ cached — unchanged since last read]\n{snapshot}",
            snapshot.lines().next().unwrap()
        ));
        assert_eq!(
            matching_snapshot(&messages, "greet.py", Some(base)),
            Some(snapshot)
        );
        // Equal size and line count cannot hide changed content.
        std::fs::write(&source, "print('new')\n").unwrap();
        assert_eq!(matching_snapshot(&messages, "greet.py", Some(base)), None);
    }

    #[test]
    fn complete_ranged_read_survives_handoff_but_changed_bytes_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_str().unwrap();
        let path = dir.path().join("guide.md");
        std::fs::write(&path, "# Guide\n\nOld usage.\n").unwrap();
        let mut messages = history(base, "guide.md");
        let args = json!({"path":"guide.md","start_line":1,"end_line":3});
        messages[1]["tool_calls"][0]["function"]["arguments"] = json!(args.to_string());
        let (output, error) = crate::file_tools::read_range::execute_args(&args, Some(base));
        assert!(!error);
        messages[2]["content"] = json!(output);
        assert!(matching_snapshot(&messages, "guide.md", Some(base)).is_some());
        std::fs::write(&path, "# Guide\n\nNew usage.\n").unwrap();
        assert!(matching_snapshot(&messages, "guide.md", Some(base)).is_none());
        let partial = json!({"path":"guide.md","start_line":2,"end_line":3});
        messages[1]["tool_calls"][0]["function"]["arguments"] = json!(partial.to_string());
        messages[2]["content"] =
            json!(crate::file_tools::read_range::execute_args(&partial, Some(base)).0);
        assert!(matching_snapshot(&messages, "guide.md", Some(base)).is_none());
    }

    #[test]
    fn missing_pruned_truncated_or_previous_task_reads_do_not_authorize_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_str().unwrap();
        let source = dir.path().join("source.txt");
        std::fs::write(&source, "known contents").unwrap();
        let messages = history(base, "source.txt");
        let mut pruned = messages.clone();
        pruned[2]["content"] = json!("[source.txt] (1 lines, 14 bytes)");
        assert_eq!(matching_snapshot(&pruned, "source.txt", Some(base)), None);
        let mut orphan = messages.clone();
        orphan.remove(1);
        assert_eq!(matching_snapshot(&orphan, "source.txt", Some(base)), None);
        let mut new_task = messages;
        new_task.push(json!({"role":"user","content":"Start another task."}));
        assert_eq!(matching_snapshot(&new_task, "source.txt", Some(base)), None);
        std::fs::write(&source, "x".repeat(9000)).unwrap();
        let truncated = history(base, "source.txt");
        assert_eq!(
            matching_snapshot(&truncated, "source.txt", Some(base)),
            None
        );
        std::fs::remove_file(source).unwrap();
        assert_eq!(
            matching_snapshot(&truncated, "source.txt", Some(base)),
            None
        );
    }
}
