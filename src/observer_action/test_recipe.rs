//! Keep test-design advice separate from a literal edit selected on accept.
use crate::tui::{agent, suggestion};
use serde_json::{json, Value};

pub(super) fn keep_as_advice<'a>(
    envelope: &mut suggestion::ObserverSuggestionEnvelope,
    obligations: impl FnOnce() -> &'a agent::task_obligations::TaskObligations,
    tool_root: Option<&str>,
    remaining: Option<usize>,
) -> Result<bool, String> {
    let Some(primary) = envelope.suggestions.first_mut() else {
        return Ok(false);
    };
    let tool = primary.suggested_tool.as_deref().unwrap_or_default();
    if primary.kind != suggestion::ObserverSuggestionKind::Edit
        || !matches!(tool, "write_file" | "patch_file" | "apply_diff")
    {
        return Ok(false);
    }
    let Some(args) = primary.suggested_args.as_object() else {
        return Ok(false);
    };
    let Some(path) = args
        .get("path")
        .and_then(Value::as_str)
        .and_then(|path| crate::task_scope::relative_path(path.trim(), tool_root))
    else {
        return Ok(false);
    };
    let rust_body = args
        .get("content")
        .and_then(Value::as_str)
        .filter(|_| tool == "write_file" && path.ends_with(".rs"));
    if args.len() != 1 && rust_body.is_none() {
        return Ok(false);
    }
    let obligations = obligations();
    if !obligations.declares_test(&path) {
        return Ok(false);
    }
    // A parseable item is only a syntax check. Macros and helper modules
    // qualify. Compilation, registration and behavior need native tests.
    if rust_body.is_some_and(|body| syn::parse_file(body).is_ok_and(|file| !file.items.is_empty()))
    {
        return Ok(false);
    }
    if primary.reason.is_empty()
        || args.len() > 2
        || !obligations.can_offer_test_recipe(remaining)
        || obligations
            .explicit_edit_paths
            .as_ref()
            .is_some_and(|scope| scope.issue(tool, &primary.suggested_args, None).is_some())
    {
        if rust_body.is_some() && primary.confidence >= 0.75 {
            return Err("A declared Rust test write requires complete Rust items as literal content. For a test scenario, give a no-tool clarify with your reason and empty arguments.".into());
        }
        return Ok(false);
    }
    primary.kind = suggestion::ObserverSuggestionKind::Clarify;
    primary.suggested_tool = None;
    primary.suggested_args = json!({});
    primary.output_effect = None;
    envelope.suggestions.truncate(1);
    envelope.response_contract = Default::default();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observer_action::{evaluate, resolve_advice, Request};

    const TEST: &str = "tests/ledger.rs";
    const REASON: &str =
        "Run the CLI on the valid fixture first. Set one incorrect parent ID and assert rejection.";

    fn messages() -> Vec<Value> {
        vec![json!({"role":"user","content":format!(
            "Extend the ledger tests.\nAllowed paths only:\n- {TEST}\n\n<task_requirements>\n{}\n</task_requirements>",
            json!({"version":1,"requirements":[{"id":"parent","description":REASON,
                "artifacts":[{"path":TEST,"kind":"test"}],
                "checks":[{"command":"cargo test --test ledger"}]}]})
        )})]
    }

    fn reply(args: Value, confidence: f32) -> String {
        json!({"summary":"Add the required scenario.","response_contract":{"required":true},
            "suggestions":[{"kind":"edit","reason":REASON,"confidence":confidence,
              "suggested_tool":"patch_file","suggested_args":args}]})
        .to_string()
    }

    fn write(content: &str) -> Value {
        json!({"summary":"Add the required scenario.","response_contract":{"required":true},
            "suggestions":[{"kind":"edit","reason":REASON,"confidence":0.92,
              "suggested_tool":"write_file","suggested_args":{"path":TEST,"content":content}},
              {"kind":"verify","reason":"Verify changes.","confidence":0.99,
              "suggested_tool":"exec","suggested_args":{"command":"cargo test --test ledger"}}]})
    }

    #[test]
    fn rust_test_instructions_cannot_replace_the_coders_literal_write_on_accept() {
        for body in [
            "Author the complete native CLI regression test file using existing APIs.",
            "既存のテストを参考にしてコマンドの回帰テストを追加してください。",
            "// Add the invalid parent case here.",
            "fn unfinished() {",
            "```rust\n#[test] fn check() {}\n```",
            "",
        ] {
            let mut raw = write(body);
            raw["suggestions"][0]["suggested_args"]["path"] = json!("./tests/ledger.rs");
            let resolved = resolve_advice(
                &raw.to_string(),
                &messages(),
                None,
                Some("/workspace"),
                Some(8),
            );
            assert!(
                resolved.test_recipe_retained && resolved.issue.is_none(),
                "{body}: {:?}",
                resolved.issue
            );
            let envelope = resolved.envelope.unwrap();
            assert_eq!(envelope.suggestions.len(), 1);
            let primary = suggestion::primary_suggestion(&envelope).unwrap();
            assert_eq!(primary.kind, suggestion::ObserverSuggestionKind::Clarify);
            assert_eq!(primary.reason, REASON);
            assert_eq!(primary.confidence, 0.92);
            assert!(primary.suggested_tool.is_none() && primary.output_effect.is_none());
            assert_eq!(primary.suggested_args, json!({}));
            assert!(!envelope.response_contract.required);
            assert!(agent::observer_continuation::Dispatch::from_advice(&envelope).is_none());
            let hint = resolved.hint.unwrap();
            assert!(hint.contains(REASON));
            assert!(body.is_empty() || !hint.contains(body));
        }
    }

    #[test]
    fn complete_rust_items_remain_literal_and_dispatchable() {
        for body in [
            "#[test] fn valid() { assert!(true); }\n",
            "mod fixtures;\ninclude!(\"tests.inc\");",
            "exercises!(valid, invalid);",
        ] {
            let raw = write(body);
            let resolved = resolve_advice(
                &raw.to_string(),
                &messages(),
                None,
                Some("/workspace"),
                Some(8),
            );
            assert!(
                !resolved.test_recipe_retained && resolved.issue.is_none(),
                "{:?}",
                resolved.issue
            );
            let envelope = resolved.envelope.unwrap();
            assert_eq!(envelope.suggestions[0].suggested_args["content"], body);
            assert!(envelope.response_contract.required);
            assert!(agent::observer_continuation::Dispatch::from_advice(&envelope).is_some());
        }
    }

    #[test]
    fn no_recipe_can_bypass_scope_capacity_or_malformed_arguments() {
        let raw = write("Write the test with these scenarios.");
        let resolve = |raw: &Value, messages: &[Value], remaining| {
            resolve_advice(
                &raw.to_string(),
                messages,
                None,
                Some("/workspace"),
                Some(remaining),
            )
        };
        let mut no_reason = raw.clone();
        no_reason["suggestions"][0]["reason"] = json!("");
        let mut untyped = raw.clone();
        untyped["suggestions"][0]["suggested_args"]["content"] = json!({"instructions":"write"});
        let mut extra = raw.clone();
        extra["suggestions"][0]["suggested_args"]["unknown"] = json!(true);
        let mut denied = messages();
        denied[0]["content"] = json!(denied[0]["content"]
            .as_str()
            .unwrap()
            .replace("- tests/ledger.rs", "- src/ledger.rs"));
        for resolved in [
            resolve(&raw, &messages(), 0),
            resolve(&raw, &messages(), 1),
            resolve(&raw, &denied, 8),
            resolve(&no_reason, &messages(), 8),
            resolve(&untyped, &messages(), 8),
            resolve(&extra, &messages(), 8),
        ] {
            assert!(
                !resolved.test_recipe_retained
                    && resolved.issue.is_some()
                    && resolved.hint.is_none()
            );
        }
        let mut uncertain = raw.clone();
        uncertain["suggestions"][0]["confidence"] = json!(0.42);
        let resolved = resolve(&uncertain, &messages(), 8);
        assert!(
            resolved.test_recipe_retained && resolved.issue.is_none() && resolved.hint.is_none()
        );
        for path in ["tests/example.txt", "tests/ledger.py"] {
            let mut text = raw.clone();
            text["suggestions"][0]["suggested_args"]["path"] = json!(path);
            let mut task = messages();
            task[0]["content"] = json!(task[0]["content"].as_str().unwrap().replace(TEST, path));
            let resolved = resolve(&text, &task, 8);
            assert!(!resolved.test_recipe_retained && resolved.issue.is_none());
        }
    }

    #[test]
    fn returns_path_only_edit_explanation_without_a_tool_or_confidence_change() {
        for confidence in [0.92, 0.42] {
            let raw = reply(json!({"path":TEST}), confidence);
            let response = evaluate(Request {
                packet: json!({"tool_root":"/workspace","work_budget":{"limit":16,"used":3}}),
                messages: messages(),
                test_command: None,
                lang: "en".into(),
                reason: "incomplete_task".into(),
                response: Some(raw.clone()),
                final_summary: None,
                repair_native: false,
            });
            assert!(response.test_recipe_retained && response.issue.is_none());
            let envelope = response.envelope.unwrap();
            let primary = suggestion::primary_suggestion(&envelope).unwrap();
            assert_eq!(primary.kind, suggestion::ObserverSuggestionKind::Clarify);
            assert_eq!(primary.reason, REASON);
            assert_eq!(primary.confidence, confidence);
            assert_eq!(primary.suggested_tool, None);
            assert_eq!(primary.suggested_args, json!({}));
            assert!(!envelope.response_contract.required && response.response_contract.is_none());
            assert_eq!(
                response
                    .hint
                    .as_ref()
                    .is_some_and(|hint| hint.contains(REASON)),
                confidence >= 0.75
            );
            assert!(response.repair_prompt.is_none());
            assert_eq!(
                suggestion::parse_observer_suggestion_envelope(&raw)
                    .unwrap()
                    .suggestions[0]
                    .suggested_tool
                    .as_deref(),
                Some("patch_file")
            );
        }
    }

    #[test]
    fn leaves_other_invalid_edits_and_executable_edits_on_the_native_path() {
        let messages = messages();
        let resolve = |args, remaining| {
            resolve_advice(
                &reply(args, 0.92),
                &messages,
                None,
                Some("/workspace"),
                Some(remaining),
            )
        };
        for (args, remaining) in [
            (json!({"path":"src/ledger.rs"}), 8),
            (json!({"path":TEST,"replace":"incomplete"}), 8),
            (json!({"path":TEST}), 0),
        ] {
            let resolved = resolve(args, remaining);
            assert!(!resolved.test_recipe_retained && resolved.issue.is_some());
        }
        let resolved = resolve(json!({"path":TEST,"search":"old","replace":"new"}), 8);
        assert!(!resolved.test_recipe_retained && resolved.issue.is_none());
    }
}
