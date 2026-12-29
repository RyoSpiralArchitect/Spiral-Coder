//! Reject malformed native transport data before it can become tool execution.
use crate::streaming::ToolCallData;
use serde_json::Value;

/// Page a single unsigned Coder read before admission. Only a smaller prefix of
/// the same interval is eligible. All subsequent gates see the actual bounds.
pub(super) fn page_read(call: &mut ToolCallData, base_url: &str) -> Option<Value> {
    use crate::{file_tools::read_range::ReadRequest, streaming::provider_metadata};
    if call.name != "read_file"
        || !call.can_rewrite()
        || provider_metadata::is_google_endpoint(base_url)
    {
        return None;
    }
    let args = serde_json::from_str::<crate::structured_output::UniqueValue>(&call.arguments)
        .ok()?
        .0;
    if !args.as_object()?.keys().all(|key| match key.as_str() {
        "path" => args[key].as_str().is_some_and(|s| !s.trim().is_empty()),
        "start_line" | "end_line" => args[key].is_u64(),
        _ => false,
    }) {
        return None;
    }
    let request = serde_json::from_value::<ReadRequest>(args).ok()?;
    let window = request.first_window()?;
    let receipt = serde_json::json!({
        "call_id":call.id, "start_line":window["start_line"],
        "requested_end_line":request.end_line, "end_line":window["end_line"]
    });
    call.arguments = window.to_string();
    Some(receipt)
}

pub(super) fn block_invalid_turn(
    messages: &mut Vec<Value>,
    text: &str,
    calls: &[ToolCallData],
) -> Option<String> {
    let hint = calls.iter().find_map(rejection)?;
    messages.push(serde_json::json!({
        "role": "assistant", "content": text,
        "tool_calls": calls.iter().map(ToolCallData::to_json).collect::<Vec<_>>()
    }));
    for call in calls {
        messages.push(serde_json::json!({
            "role": "tool", "tool_call_id": call.id,
            "content": format!("GOVERNOR BLOCKED\n\n{hint}")
        }));
    }
    Some(hint)
}

pub(super) fn rejection(call: &ToolCallData) -> Option<String> {
    let issue = match serde_json::from_str::<Value>(&call.arguments) {
        Ok(Value::Object(_)) => return None,
        Ok(_) => "arguments must be a JSON object, not a scalar or array".to_string(),
        Err(error) => {
            let end = if error.is_eof() {
                " The arguments ended before the JSON value was complete, possibly at the output limit."
            } else {
                ""
            };
            format!("invalid JSON: {error}.{end}")
        }
    };
    Some(format!(
        "[Tool arguments] {}: {issue}\nNo tool was executed and no workspace failure was observed. Retry one native tool call with a complete JSON object matching its schema. For edits, prefer a small patch_file search/replace over rewriting a long file; split large edits across calls. Do not send a raw shell command as exec arguments. Preserve the existing task, checks and report obligations.",
        call.name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, arguments: &str) -> ToolCallData {
        ToolCallData {
            id: "native".into(),
            name: name.into(),
            arguments: arguments.into(),
            thought_signature: None,
        }
    }

    #[test]
    fn oversized_read_uses_the_same_first_window_as_a_manual_retry() {
        use crate::file_tools::read_range::{execute_args, matches_range_header};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str();
        let name = "ledger.rs";
        std::fs::write(
            dir.path().join(name),
            (1..=410).map(|i| format!("line {i}\n")).collect::<String>(),
        )
        .unwrap();
        for (start, end) in [(130, 400), (1, 240), (200, 430)] {
            let args = serde_json::json!({"path":name,"start_line":start,"end_line":end});
            assert!(execute_args(&args, root).1);
            let mut action = call("read_file", &args.to_string());
            let receipt = page_read(&mut action, "http://localhost:8111").unwrap();
            let last = start + 199;
            assert_eq!(
                receipt,
                serde_json::json!({"call_id":"native","start_line":start,
                "end_line":last,"requested_end_line":end})
            );
            let manual = serde_json::json!({"path":name,"start_line":start,"end_line":last});
            let actual: Value = serde_json::from_str(&action.arguments).unwrap();
            assert_eq!(actual, manual);
            let (output, failed) = execute_args(&actual, root);
            assert!(!failed);
            assert_eq!(output, execute_args(&manual, root).0);
            assert!(matches_range_header(
                &action.arguments,
                output.lines().next().unwrap()
            ));
            assert!(!matches_range_header(
                &args.to_string(),
                output.lines().next().unwrap()
            ));
            assert_eq!(output.lines().last().unwrap(), format!("line {last}"));
            assert!(page_read(&mut action, "").is_none());
        }
    }

    #[test]
    fn paging_never_changes_other_arguments_or_signed_reads() {
        let wide = r#"{"path":"file","end_line":201}"#;
        for raw in [
            r#"{"path":"file","start_line":0,"end_line":300}"#,
            r#"{"path":"file","end_line":200}"#,
            r#"{"path":"file","start_line":null,"end_line":210}"#,
            r#"{"path":"file","end_line":"210"}"#,
            r#"{"path":"file","end_line":201,"end_line":250}"#,
            r#"{"path":"file","end_line":201,"unknown":true}"#,
            r#"{"path":"file","path":"other","end_line":201}"#,
            r#"{"path":" ","end_line":210}"#,
        ] {
            let mut a = call("read_file", raw);
            assert!(page_read(&mut a, "").is_none(), "{raw}");
            assert_eq!(a.arguments, raw);
        }
        let mut a = call("read_file", wide);
        assert!(page_read(
            &mut a,
            "https://generativelanguage.googleapis.com/v1beta/openai"
        )
        .is_none());
        a.thought_signature = crate::streaming::provider_metadata::ThoughtSignature::from_call(
            &serde_json::json!({"extra_content":{"google":{"thought_signature":"sig"}}}),
        )
        .unwrap();
        assert!(page_read(&mut a, "").is_none());
        assert_eq!(a.arguments, wide);
        assert!(page_read(&mut call("write_file", wide), "").is_none());
        let mut a = call("read_file", wide);
        assert_eq!(page_read(&mut a, "").unwrap()["end_line"], 200);
    }

    #[test]
    fn rejects_truncation_and_non_objects_without_guessing_arguments() {
        for name in [
            "exec",
            "write_file",
            "patch_file",
            "apply_diff",
            "read_file",
            "done",
        ] {
            for arguments in [
                "{\"path\":\"x\",\"content\":\"unfinished",
                "[]",
                "null",
                "7",
                "\"pwd\"",
                "printf danger > receipt.txt",
            ] {
                let hint = rejection(&call(name, arguments)).unwrap();
                assert!(hint.contains("[Tool arguments]"));
                assert!(hint.contains("No tool was executed"));
                assert!(
                    !hint.contains("danger"),
                    "Do not repeat unparsed payload as an executable suggestion"
                );
            }
        }
        assert!(rejection(&call("write_file", "{\"content\":\"unfinished"))
            .unwrap()
            .contains("output limit"));
    }

    #[test]
    fn valid_objects_and_literal_source_escapes_are_left_unchanged() {
        for arguments in [
            "{}",
            "{\"command\":\"printf test\"}",
            r#"{"path":"a.py","search":"print(\"\\n\")","replace":"print(\"\\t\")"}"#,
        ] {
            assert!(rejection(&call("patch_file", arguments)).is_none());
        }
    }

    #[test]
    fn a_malformed_turn_preserves_every_call_and_matches_every_refusal() {
        let valid = call("read_file", "{\"path\":\"note.txt\"}");
        let mut bad = call("exec", "printf unsafe");
        bad.id = "bad".into();
        bad.thought_signature = crate::streaming::provider_metadata::ThoughtSignature::from_call(
            &serde_json::json!({"extra_content":{"google":{"thought_signature":"opaque-marker"}}}),
        )
        .unwrap();
        let calls = [valid, bad];
        let mut messages = Vec::new();
        assert!(block_invalid_turn(&mut messages, "response", &calls).is_some());
        assert_eq!(
            messages[0]["tool_calls"],
            serde_json::json!(calls.iter().map(ToolCallData::to_json).collect::<Vec<_>>())
        );
        assert_eq!(messages.len(), 3);
        for (index, call) in calls.iter().enumerate() {
            assert_eq!(messages[index + 1]["tool_call_id"], call.id);
            assert!(messages[index + 1]["content"]
                .as_str()
                .unwrap()
                .starts_with("GOVERNOR BLOCKED"));
        }
    }
}
