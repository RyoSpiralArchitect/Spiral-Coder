//! Give the Coder an admissible next observation for an unobserved pending guide.
use crate::tui::{
    agent::{self, task_obligations::TaskObligations},
    suggestion::{self, ObserverSuggestionEnvelope, ObserverSuggestionKind},
};
use serde_json::{json, Value};

pub(super) fn select_read(
    envelope: &mut ObserverSuggestionEnvelope,
    work: &TaskObligations,
    messages: &[Value],
    test: Option<&str>,
    root: Option<&str>,
    remaining: Option<usize>,
) -> Option<String> {
    let Some(action) = suggestion::primary_suggestion(envelope).filter(|action| {
        action.confidence >= 0.75
            && matches!(
                action.suggested_tool.as_deref(),
                Some("patch_file" | "apply_diff")
            )
    }) else {
        return None;
    };
    let Some(path) = action.suggested_args["path"]
        .as_str()
        .and_then(|path| work.unobserved_pending_guide(messages, path, root))
    else {
        return None;
    };
    let mut alternative = envelope.clone();
    let read = json!({"path":path});
    let action = &mut alternative.suggestions[0];
    action.kind = ObserverSuggestionKind::Read;
    action.suggested_tool = Some("read_file".into());
    action.suggested_args = read.clone();
    action.output_effect = None;
    action.reason = format!("No retained native read or search supports editing {path}. Use the returned bytes before preparing the edit.");
    alternative.summary = format!("Read the pending declared guide at {path} before editing.");
    alternative.primary_blocker = "The guide's edit anchor is unobserved.".into();
    alternative.quickest_check.clear();
    alternative.why_this_first.clear();
    alternative.fallback.clear();
    alternative.response_contract.note.clear();
    let raw = serde_json::to_string(&alternative).expect("read advice serializes");
    if let Some(issue) = super::validate_advice(&raw, messages, test, root, remaining)
        .or_else(|| agent::advisory_observation::block(messages, test, root, "read_file", &read))
    {
        return Some(format!(
            "The guide edit lacks retained evidence, and its read prerequisite is blocked. {issue}"
        ));
    }
    *envelope = alternative;
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_native_guide_anchor_replaces_only_the_executable_offer() {
        let task = concat!(
            "Fix the parser and update the guide.\n<task_requirements>\n",
            r#"{"version":1,"requirements":[{"id":"parser","description":"Repair the parser","artifacts":[{"path":"settings.py","kind":"source"},{"path":"docs/settings.md","kind":"documentation"}],"checks":[{"command":"python3 -m unittest"}]}]}"#,
            "\n</task_requirements>"
        );
        let mut messages = vec![json!({"role":"user","content":task})];
        let exchange = |id: &str, tool: &str, args: Value, content: &str| {
            [
                json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":tool,"arguments":args.to_string()}}]}),
                json!({"role":"tool","tool_call_id":id,"content":content}),
            ]
        };
        messages.extend(exchange(
            "edit",
            "patch_file",
            json!({"path":"settings.py"}),
            "OK: patched 'settings.py'",
        ));
        let offered = json!({
            "summary":"Update the guide", "suggestions":[{
                "kind":"edit","confidence":0.98,"reason":"Patch the guide",
                "suggested_tool":"patch_file",
                "suggested_args":{"path":"docs/settings.md","search":"old","replace":"new"}
            }]
        });
        let resolve = |messages: &[Value]| {
            super::super::resolve_advice(
                &offered.to_string(),
                messages,
                None,
                Some("/work"),
                Some(6),
            )
        };
        let result = resolve(&messages);
        assert!(result.issue.is_none());
        let env = result.envelope.unwrap();
        assert_eq!(
            env.suggestions[0].suggested_tool.as_deref(),
            Some("read_file")
        );
        assert_eq!(
            env.suggestions[0].suggested_args,
            json!({"path":"docs/settings.md"})
        );
        assert_eq!(
            env.runtime_replaced_proposal.unwrap().suggested_args,
            offered["suggestions"][0]["suggested_args"]
        );
        let mut searched = messages.clone();
        searched.extend(exchange(
            "search",
            "search_files",
            json!({"pattern":"old","path":"docs"}),
            "[search] — 1 hit\ndocs/settings.md:1:old",
        ));
        let env = resolve(&searched).envelope.unwrap();
        assert!(env.runtime_replaced_proposal.is_none());
        assert_eq!(
            env.suggestions[0].suggested_tool.as_deref(),
            Some("patch_file")
        );
        messages.extend(exchange(
            "read",
            "read_file",
            json!({"path":"docs/settings.md"}),
            "[docs/settings.md] (1 lines, 4 bytes)\nold\n",
        ));
        let env = resolve(&messages).envelope.unwrap();
        assert!(env.runtime_replaced_proposal.is_none());
    }
}
