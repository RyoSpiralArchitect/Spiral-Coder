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

/// The horizon normally includes only the opening line. For an authored
/// count comparison, quote the one line naming its field, even when it
/// contradicts the hypothetical default. Never pick between competing lines.
fn human_task_line(obligations: &Value) -> Option<&str> {
    let task = &obligations["work_progress"]["original_human_task"];
    if task["truncated"] != false {
        return None;
    }
    let mut fields = obligations["authored_test_failure"]["sites"]
        .as_array()?
        .iter()
        .map(|site| &site["assertion"]["input_omissions"])
        .filter(|input| input["if_default"].is_object())
        .filter_map(|input| input["field"].as_str());
    let field = fields.next()?;
    if field.is_empty() || fields.any(|other| other != field) {
        return None;
    }
    let prose = task["text"].as_str()?.split("<task_requirements>").next()?;
    let mut matches = prose.lines().filter(|line| {
        line.split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|word| word == field)
    });
    let line = matches.next()?;
    (matches.next().is_none() && line.chars().count() <= 384).then_some(line)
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
    let mut context = json!({"task_horizon":super::strategy::horizon(packet),"required_diagnostic_read":obligations["required_diagnostic_read"],
        "pending_recovery":obligations["pending_recovery"], "pending_exact_checks":obligations["pending_exact_checks"],
        "latest_executed_action":last_action});
    if let Some(line) = human_task_line(obligations) {
        if context["task_horizon"]["human_objective_excerpt"] != line {
            context["human_task_line"] = json!(line);
        }
    }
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
    fn count_diagnosis_quotes_one_complete_human_line_without_deciding_the_rule() {
        let line = "- A missing tier means free. Keep exceptions for guests.";
        let mut packet = json!({"task_obligations":{
            "work_progress":{"original_human_task":{"text":format!("Fix accounting.\n{line}\nUnrelated details."),"truncated":false}},
            "authored_test_failure":{"sites":[{"assertion":{"input_omissions":{
                "field":"tier","if_default":{"value":"free","explicit_plus_absent":"2 + 1 = 3"}
            }}}]}
        }});
        let rendered = prompt(&packet, "en");
        assert!(rendered.contains(line), "{rendered}");
        assert!(!rendered.contains("Unrelated details"));
        let mut opening = packet.clone();
        opening["task_obligations"]["work_progress"]["original_human_task"]["text"] = json!(line);
        assert_eq!(prompt(&opening, "en").matches(line).count(), 1);
        let mut ambiguous = packet.clone();
        ambiguous["task_obligations"]["authored_test_failure"]["sites"]
            .as_array_mut()
            .unwrap()
            .push(json!({"assertion":{"input_omissions":{"field":"level","if_default":{"value":"free"}}}}));
        assert!(!prompt(&ambiguous, "en").contains(line));
        let original = &mut packet["task_obligations"]["work_progress"]["original_human_task"];
        original["truncated"] = json!(true);
        assert!(!prompt(&packet, "en").contains(line));
        for prose in [
            format!("Fix accounting.\n{line}\nOverride tier for all guests."),
            "Fix accounting.\nA missing sub_tier means free.".to_owned(),
            format!("Fix accounting.\n<task_requirements>\n{line}"),
            format!("Fix accounting.\n{line}{}", "猫".repeat(500)),
        ] {
            packet["task_obligations"]["work_progress"]["original_human_task"] =
                json!({"text":prose,"truncated":false});
            assert!(!prompt(&packet, "en").contains("human_task_line"));
        }
        let contrary = "A missing tier means paid.";
        packet["task_obligations"]["work_progress"]["original_human_task"]["text"] =
            json!(format!("Fix accounting.\n{contrary}"));
        assert!(prompt(&packet, "en").contains(contrary));
        packet["task_obligations"]["authored_test_failure"]["sites"][0]["assertion"]
            ["input_omissions"]["if_default"] = Value::Null;
        assert!(!prompt(&packet, "en").contains(contrary));
    }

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
