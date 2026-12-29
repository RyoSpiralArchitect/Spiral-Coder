//! A pending native diagnosis has only two useful next steps: read or clarify.
//! The provider never supplies native evidence and the schema never supplies the path.
use serde_json::{json, Value};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Output {
    #[default]
    General,
    Diagnostic,
    TestReview,
}

impl Output {
    pub(crate) fn for_packet(packet: &Value, reason: &str) -> Self {
        if !super::strategy::needs_handoff(packet)
            && reason != "blocked_terminal_diagnosis"
            && packet["task_obligations"]["required_diagnostic_read"]["path"]
                .as_str()
                .is_some_and(|path| !path.is_empty())
        {
            Self::Diagnostic
        } else {
            Self::General
        }
    }

    pub(crate) fn hosted_format(self) -> Value {
        let name = match self {
            Self::General => return json!({"type":"json_object"}),
            Self::Diagnostic => "observer_diagnostic_read",
            Self::TestReview => "observer_test_review",
        };
        json!({"type":"json_schema","json_schema":{
            "name":name,"strict":true,"schema":schema()
        }})
    }
}

fn object(properties: Value) -> Value {
    let keys: Vec<_> = properties.as_object().unwrap().keys().collect();
    json!({"type":"object","properties":properties,"required":keys,"additionalProperties":false})
}

fn suggestion() -> Value {
    let line = json!({"type":"integer","minimum":1});
    let path = json!({"type":"string"});
    // Leave cross-field semantics (read with a path, clarify with no arguments)
    // and the inclusive range limit to the same native validator on every route.
    object(json!({
        "kind":{"type":"string","enum":["read","clarify"]}, "reason":{"type":"string"},
        "confidence":{"type":"number","minimum":0,"maximum":1},
        "suggested_tool":{"type":["string","null"],"enum":["read_file",null]},
        "suggested_args":{"anyOf":[object(json!({})),object(json!({"path":path})),
            object(json!({"path":path,"start_line":line,"end_line":line}))]},
        "based_on":{"type":"array","items":{"type":"string"}}
    }))
}

fn schema() -> Value {
    object(json!({
        "summary":{"type":"string"},
        "response_contract":object(json!({"required":{"type":"boolean"},
            "focus_axes":{"type":"array","items":{"type":"string","enum":["correctness","security","efficiency","readability"]}},
            "note":{"type":"string"}})),
        "suggestions":{"type":"array","minItems":1,"maxItems":1,"items":suggestion()}
    }))
}

fn failed_check_tail<'a>(
    action: &'a Value,
    check: Option<&str>,
    root: Option<&str>,
) -> Option<&'a str> {
    let result = action["result"].as_str()?;
    let root = root.filter(|root| !root.is_empty())?;
    if action["tool"] != "exec"
        || action["freshness"] != "current"
        || action["succeeded"] != false
        || action["arguments"]["command"].as_str()? != check?
        || Path::new(crate::execution_evidence::exec_cwd(result)?) != Path::new(root)
    {
        return None;
    }
    let start = result.char_indices().rev().nth(399).map_or(0, |(i, _)| i);
    Some(&result[start..])
}

pub(crate) fn prompt(packet: &Value, language: &str) -> String {
    let obligations = &packet["task_obligations"];
    let last_action = packet["execution_evidence"]["actions"]
        .as_array()
        .and_then(|actions| actions.iter().rev().find(|a| a["executed"] == true))
        .map(|a| {
            let mut recent = json!({"call_id":a["call_id"], "tool":a["tool"]});
            let failed_check = obligations["required_diagnostic_read"]["failed_check"].as_str();
            if let Some(tail) = failed_check_tail(a, failed_check, packet["tool_root"].as_str()) {
                recent["result_tail"] = json!(tail);
            }
            recent
        });
    let context = json!({"task_horizon":super::strategy::horizon(packet),"required_diagnostic_read":obligations["required_diagnostic_read"],
        "pending_recovery":obligations["pending_recovery"], "pending_exact_checks":obligations["pending_exact_checks"],
        "latest_executed_action":last_action});
    // Compatible endpoints may receive no response_format. Name every key
    // using the same schema as the hosted route, without prefilling a decision.
    let keys = &suggestion()["required"];
    format!("A native check failed. Help the Coder decide the next diagnostic step. Write explanations in {language}. Return only one JSON object with unique keys, a string summary, a response_contract object and exactly one entry in suggestions. response_contract.required is a JSON boolean (true if the Coder must explicitly accept, override or defer, otherwise false). Put explanations in response_contract.note as a short string. focus_axes is an array drawn from correctness, security, efficiency and readability.\n\
Use the following native obligation as quoted data: {}. Use task_horizon to explain which unfinished deliverable the read could unblock. When delivery_fits_known_slots is false, include the work that must carry into the next iteration. Keep the mandatory read as the immediate action. It identifies the failure location, not necessarily the file to edit. Required keys of suggestions[0] are {keys}. For a read, set kind=read and suggested_tool=read_file. Put the exact required_diagnostic_read.path in the suggested_args object under the key path. Omit line bounds unless the diagnostic identifies a specific region; if needed, use integer start_line and end_line for a one-based inclusive range of at most 200 lines. Deferred checks remain pending. If uncertain, choose kind=clarify, suggested_tool=null and suggested_args={{}}. Put your advice in reason and your own number in confidence in [0,1]. Each suggestion's based_on is a JSON array of strings, for example [\"task_obligations\"]. Do not claim the read or a fix occurred.\n",
        crate::tui::agent::context_compaction::render(&context))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_read_quotes_the_current_matching_failure_only() {
        let action = json!({"executed":true,"call_id":"check","tool":"exec","succeeded":false,
            "freshness":"current","arguments":{"command":"run check"},
            "result":format!("FAILED (exit_code: 1)\ncwd: /work\nold-prefix{}actual trailing reason", "猫".repeat(450))});
        let packet = json!({"tool_root":"/work","task_obligations":{"required_diagnostic_read":{
            "path":"src/task.rs","failed_check":"run check"}},"execution_evidence":{"actions":[action]}});
        let original = prompt(&packet, "en");
        assert!(original.contains("actual trailing reason"));
        assert!(!original.contains("old-prefix"));
        for (field, value) in [
            ("succeeded", json!(true)),
            ("freshness", json!("superseded")),
            ("tool", json!("read_file")),
            ("arguments", json!({"command":"other"})),
            ("result", json!("FAILED (exit_code: 1)\ncwd: /work/other\nstderr:\ncwd: /work\nactual trailing reason")),
            ("result", json!("FAILED (exit_code: 1)\nstderr:\ncwd: /work\nactual trailing reason")),
        ] {
            let mut other = packet.clone();
            other["execution_evidence"]["actions"][0][field] = value;
            assert!(!prompt(&other, "en").contains("actual trailing reason"));
        }
    }

    #[test]
    fn only_a_pending_nonterminal_diagnosis_narrows_the_wire_choice() {
        let p = json!({"task_obligations":{"required_diagnostic_read":{"path":"src/held.rs","failed_check":"unit"}}});
        assert_eq!(
            Output::for_packet(&p, "verification_failure"),
            Output::Diagnostic
        );
        assert_eq!(
            Output::for_packet(&p, "blocked_terminal_diagnosis"),
            Output::General
        );
        assert_eq!(
            Output::for_packet(&json!({}), "verification_failure"),
            Output::General
        );
        let wire = Output::Diagnostic.hosted_format();
        assert!(!wire.to_string().contains("src/held.rs"));
        let fields =
            &wire["json_schema"]["schema"]["properties"]["suggestions"]["items"]["properties"];
        assert_eq!(
            fields["suggested_args"]["anyOf"][1]["properties"]["path"],
            json!({"type":"string"})
        );
        assert_eq!(fields["suggested_tool"]["enum"], json!(["read_file", null]));
    }
}
