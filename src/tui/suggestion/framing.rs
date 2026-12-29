//! Recover bounded framing defects while preserving authored values.
use serde::Serialize;
use serde_json::Value;

mod repeated_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Recovery {
    OpeningBrace,
    OpeningBraceAndQuote,
    RepeatedIdenticalSummary,
    RepeatedIdenticalPrimaryBlocker,
    RepeatedReadClosers,
    ReadBoundsAliases,
    SingleHandoffReference,
    SingleHandoffSuggestion,
    ReplayAppendValueClosingBrace,
}

pub(super) fn object(raw: &str) -> Result<(Value, Option<Recovery>), String> {
    if raw.len() > 64 * 1024 {
        return Err("structured output exceeds 64 KiB".into());
    }
    let original_error = match crate::structured_output::object(raw) {
        Ok(parsed) => {
            let mut value = parsed.value;
            let recovery = if parsed.prefix.trim().is_empty() && parsed.suffix.trim().is_empty() {
                repair_handoff_array(&mut value)
                    .or_else(|| repair_replay_append_value(&mut value))
                    .or_else(|| repair_read_bounds(&mut value))
            } else {
                None
            };
            return Ok((value, recovery));
        }
        Err(error) => error,
    };
    let text = raw.trim();
    if text.starts_with('{') {
        if let Some(value) = repeated_read_closers(text) {
            return Ok((value, Some(Recovery::RepeatedReadClosers)));
        }
        // A complete object may repeat one display field exactly once. Never
        // compose repairs, or extract an inner object from a broken envelope.
        for (field, recovery) in [
            ("summary", Recovery::RepeatedIdenticalSummary),
            ("primary_blocker", Recovery::RepeatedIdenticalPrimaryBlocker),
        ] {
            if let Ok(value) = repeated_text::object(raw, field) {
                return Ok((value, Some(recovery)));
            }
        }
        return Err(original_error);
    }
    // An opening delimiter can only precede an exact known envelope key.
    for key in [
        "summary",
        "primary_blocker",
        "scores",
        "response_contract",
        "suggestions",
        "quickest_check",
        "why_this_first",
        "fallback",
    ] {
        for (prefix, head, recovery) in [
            ("{", format!("\"{key}\""), Recovery::OpeningBrace),
            ("{\"", format!("{key}\""), Recovery::OpeningBraceAndQuote),
        ] {
            if text
                .strip_prefix(&head)
                .is_some_and(|rest| rest.trim_start().starts_with(':'))
            {
                // The shared parser rejects duplicate keys at every depth,
                // competing objects, truncation and non-JSON trailing content.
                let repaired = format!("{prefix}{text}");
                let parsed = crate::structured_output::object(&repaired)?;
                if !parsed.prefix.is_empty() || !parsed.suffix.trim().is_empty() {
                    return Err("recovered envelope must contain exactly one JSON object".into());
                }
                return Ok((parsed.value, Some(recovery)));
            }
        }
    }
    Err(original_error)
}

// A single read can end with the array/object closing pair twice.
// Parse the entire remainder strictly. Do not strip arbitrary punctuation,
// choose between objects, or rewrite tool arguments.
fn repeated_read_closers(text: &str) -> Option<Value> {
    let body = text.strip_suffix("]}")?;
    if !body.ends_with("]}") {
        return None;
    }
    let parsed = crate::structured_output::object(body).ok()?;
    if !parsed.prefix.is_empty() || !parsed.suffix.is_empty() {
        return None;
    }
    let value = parsed.value;
    let [entry] = value["suggestions"].as_array()?.as_slice() else {
        return None;
    };
    (value["response_contract"]["required"].is_boolean()
        && entry["kind"] == "read"
        && entry["suggested_tool"] == "read_file"
        && entry["suggested_args"].is_object())
    .then_some(value)
}

// A diagnostic read may transpose both boundary keys. Only recover the
// complete, unambiguous pair on a single read. Never drop an unknown key
// or turn an invalid range into an unbounded read.
fn repair_read_bounds(value: &mut Value) -> Option<Recovery> {
    if !value["response_contract"]["required"].is_boolean() {
        return None;
    }
    let [entry] = value.get_mut("suggestions")?.as_array_mut()?.as_mut_slice() else {
        return None;
    };
    if entry["kind"] != "read" || entry["suggested_tool"] != "read_file" {
        return None;
    }
    let args = entry.get_mut("suggested_args")?;
    if args.as_object()?.len() != 3 || args["path"].as_str()?.trim().is_empty() {
        return None;
    }
    let request = crate::file_tools::read_range::ReadRequest {
        path: args["path"].as_str()?.to_owned(),
        start_line: Some(args["line_start"].as_u64()?.try_into().ok()?),
        end_line: Some(args["line_end"].as_u64()?.try_into().ok()?),
    };
    request.bounds().ok()?;
    *args = serde_json::to_value(request).ok()?;
    Some(Recovery::ReadBoundsAliases)
}

// Recover one array boundary in an explicitly advisory, no-tool handoff.
fn repair_handoff_array(value: &mut Value) -> Option<Recovery> {
    if value["response_contract"]["required"] != false {
        return None;
    }
    let suggestions = value.get_mut("suggestions")?;
    if suggestions.is_object() {
        if !advisory_clarification(suggestions)
            || !suggestions["based_on"]
                .as_array()
                .is_some_and(|refs| refs.iter().all(Value::is_string))
        {
            return None;
        }
        *suggestions = Value::Array(vec![suggestions.take()]);
        return Some(Recovery::SingleHandoffSuggestion);
    }
    let [entry] = suggestions.as_array_mut()?.as_mut_slice() else {
        return None;
    };
    if !advisory_clarification(entry) {
        return None;
    }
    let reference = entry.get_mut("based_on")?;
    if !reference
        .as_str()
        .is_some_and(|text| !text.trim().is_empty() && text.chars().count() <= 800)
    {
        return None;
    }
    *reference = Value::Array(vec![reference.take()]);
    Some(Recovery::SingleHandoffReference)
}

/// Preserve the exact object bytes when the remainder is one stray delimiter.
/// Require a runnable case target before recovering a structured replay append.
fn repair_replay_append_value(envelope: &mut Value) -> Option<Recovery> {
    let primary = envelope
        .get_mut("suggestions")?
        .as_array_mut()?
        .first_mut()?;
    if primary["suggested_tool"] != "patch_file" {
        return None;
    }
    let args = primary.get_mut("suggested_args")?;
    let path = args["path"].as_str()?;
    if !crate::tui_replay::is_replay_spec(path) || args["json_pointer"] != "/cases/-" {
        return None;
    }
    let corrected = args["json_value"].as_str()?.strip_suffix('}')?;
    let parsed = crate::structured_output::object(corrected).ok()?;
    if !parsed.prefix.trim().is_empty() || !parsed.suffix.trim().is_empty() {
        return None;
    }
    let mut candidate = args.clone();
    candidate["json_value"] = Value::String(corrected.to_owned());
    let preflight = crate::tui_replay::case_append_preflight(path, &candidate)?;
    if preflight["status"] != "target_resolved" {
        return None;
    }
    *args = candidate;
    Some(Recovery::ReplayAppendValueClosingBrace)
}

fn advisory_clarification(entry: &Value) -> bool {
    entry["kind"] == "clarify"
        && entry["reason"]
            .as_str()
            .is_some_and(|reason| !reason.trim().is_empty())
        && entry.get("suggested_tool") == Some(&Value::Null)
        && entry["suggested_args"]
            .as_object()
            .is_some_and(|args| args.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_repeated_envelope_end_preserves_the_single_read() {
        let advice = json!({"summary":"Inspect ]} 🐈", "response_contract":{"required":false},
            "suggestions":[{"kind":"read","confidence":0.92,"reason":"inspect input",
            "based_on":["task_obligations"],"suggested_tool":"read_file","suggested_args":{"path":"tests/a.rs"}}]});
        // Emit suggestions last, regardless of the JSON map's sort order.
        let body = format!(
            "{{\"summary\":{},\"response_contract\":{},\"suggestions\":{}}}",
            advice["summary"], advice["response_contract"], advice["suggestions"]
        );
        let raw = format!("{body}]}}");
        let (parsed, recovery) = object(&raw).expect("one duplicated array/object close");
        assert_eq!(parsed, advice);
        assert_eq!(
            serde_json::to_value(recovery).unwrap(),
            "repeated_read_closers"
        );
        assert!(super::super::transport_issue_for_raw(&raw).is_none());
        assert!(super::super::validation_issue_for_raw(&raw).is_none());
        let required = raw.replace("\"required\":false", "\"required\":true");
        let mut expected = advice.clone();
        expected["response_contract"]["required"] = json!(true);
        assert_eq!(object(&required).unwrap().0, expected);
        assert!(
            super::super::parse_observer_suggestion_envelope(&required)
                .unwrap()
                .response_contract
                .required
        );
        // A recoverable delimiter does not make an invalid read admissible.
        let oversized = required.replace("\"path\":", "\"end_line\":201,\"path\":");
        assert!(super::super::validation_issue_for_raw(&oversized).is_some());
        for invalid in [
            format!("[{raw}"),
            format!("note {raw}"),
            format!("{raw} text"),
            format!("{raw}]}}"),
            format!("{advice}}}"),
            format!("{advice}]"),
            format!("{advice} {raw}"),
            raw[1..].to_string(),
            raw.replace("\"path\":", "\"path\":\"other\",\"path\":"),
            raw.replace("\"read_file\"", "\"write_file\""),
            raw.replace("\"read\"", "\"edit\""),
            raw.replace("\"required\":false", "\"required\":\"true\""),
            raw.replace("\"required\":false", "\"note\":\"read\""),
            raw.replace("\"suggestions\":[", "\"suggestions\":[{},"),
        ] {
            assert!(object(&invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn repairs_a_complete_read_pair_before_contract_selection() {
        let advice = |required: bool, args: Value| {
            json!({"summary":"Inspect the error",
            "response_contract":{"required":required},
            "suggestions":[{"kind":"read","confidence":0.97,"reason":"inspect input",
            "based_on":["task_obligations"],"suggested_tool":"read_file","suggested_args":args}]})
        };
        for required in [true, false] {
            let raw = advice(
                required,
                json!({"path":"src/a.rs","line_start":90,"line_end":135}),
            )
            .to_string();
            let canonical = advice(
                required,
                json!({"path":"src/a.rs","start_line":90,"end_line":135}),
            );
            let (parsed, recovery) = object(&raw).unwrap();
            assert_eq!(parsed, canonical);
            assert_eq!(recovery, Some(Recovery::ReadBoundsAliases));
            assert_eq!(object(&canonical.to_string()).unwrap().1, None);
            let envelope = super::super::parse_observer_suggestion_envelope(&raw).unwrap();
            assert_eq!(envelope.response_contract.required, required);
            assert_eq!(
                envelope.suggestions[0].suggested_args,
                canonical["suggestions"][0]["suggested_args"]
            );
            assert!(super::super::validation_issue_for_raw(&raw).is_none());
            assert!(
                object(&raw.replace("\"line_start\":", "\"line_start\":4,\"line_start\":"))
                    .is_err()
            );
            assert!(super::super::validation_issue_for_raw(&format!("{raw}]}}")).is_some());
        }
        for args in [
            json!({"path":"a","line_start":2}),
            json!({"path":"a","end_line":9,"line_start":2}),
            json!({"path":"a","line_end":9,"line_start":2,"start_line":3}),
            json!({"path":"a","line_end":9,"line_start":2,"extra":false}),
            json!({"path":"a","line_start":2,"line_end":"9"}),
            json!({"path":"a","line_start":0,"line_end":9}),
            json!({"path":"a","line_start":2,"line_end":1}),
            json!({"path":"a","line_start":2,"line_end":202}),
            json!({"path":"a","offset":3}),
        ] {
            let raw = advice(true, args).to_string();
            assert_eq!(object(&raw).unwrap().1, None);
            assert!(
                super::super::validation_issue_for_raw(&raw).is_some(),
                "{raw}"
            );
        }
    }

    #[test]
    fn repairs_only_one_closing_brace_after_a_valid_replay_append_value() {
        let path = ".spiral-coder/tui_replay.json";
        let case = json!({"id":"range","prompt":"Inspect the range.",
            "coder_messages":[{"role":"assistant","content":"[GOVERNOR BLOCK] Check range."}],
            "observer_response":{"summary":"Read the range."},
            "checks":[{"kind":"suggestion_parsed"}]})
        .to_string();
        let envelope = |path: &str, body: &str| {
            json!({"suggestions":[
                {"kind":"edit","confidence":0.88,"suggested_tool":"patch_file",
                 "suggested_args":{"path":path,"json_pointer":"/cases/-","json_value":body}}
            ]})
            .to_string()
        };
        let invalid = format!("{case}}}");
        let raw = envelope(path, &invalid);
        let (fixed, recovery) = object(&raw).unwrap();
        assert_eq!(recovery, Some(Recovery::ReplayAppendValueClosingBrace));
        assert_eq!(
            fixed,
            json!({"suggestions":[{
                "kind":"edit","confidence":0.88,"suggested_tool":"patch_file",
                "suggested_args":{"path":path,"json_pointer":"/cases/-","json_value":case}
            }]})
        );
        assert!(super::super::validation_issue_for_raw(&raw).is_none());
        for raw in [
            envelope("other.json", &invalid),
            envelope(path, &format!("{invalid}}}")),
            envelope(path, &format!("intro {invalid}")),
            envelope(path, r#"{"id":"range","id":"other"}}"#),
            envelope(
                path,
                r#"{"id":"range","prompt":"Inspect the range.","observer_response":{},"checks":[]}}"#,
            ),
        ] {
            assert_eq!(object(&raw).unwrap().1, None);
            assert!(super::super::validation_issue_for_raw(&raw).is_some());
        }
    }

    #[test]
    fn only_the_opening_delimiters_change() {
        let value = json!({"summary":"Inspect 🐈‍⬛ {literal}", "fallback":null,
            "suggestions":[{"kind":"read","confidence":0.9,"suggested_tool":"read_file",
                "suggested_args":{"path":"src/lib.rs","start_line":140,"end_line":200}}]});
        // Serialize this field first to exercise both observed truncations.
        let raw = format!(
            "{{\"summary\":{},\"fallback\":null,\"suggestions\":{}}}",
            value["summary"], value["suggestions"]
        );
        assert_eq!(object(&raw).unwrap(), (value.clone(), None));
        for (offset, kind) in [
            (1, Recovery::OpeningBrace),
            (2, Recovery::OpeningBraceAndQuote),
        ] {
            assert_eq!(object(&raw[offset..]).unwrap(), (value.clone(), Some(kind)));
            let env = super::super::parse_observer_suggestion_envelope(&raw[offset..]).unwrap();
            assert_eq!(
                env.suggestions[0].suggested_args,
                value["suggestions"][0]["suggested_args"]
            );
            assert_eq!(super::super::validation_issue_for_raw(&raw[offset..]), None);
        }
    }

    #[test]
    fn incomplete_ambiguous_and_duplicate_values_are_not_repaired() {
        for raw in [
            "\"summary\":\"x\"", "summary:\"x\"}", "\"unknown\":1}",
            "Here: \"summary\":\"x\"}", "```json\n\"summary\":\"x\"}\n```",
            "\"summary\":\"x\"} trailing", "\"summary\":\"x\"} {}",
            "\"summary\":\"x\",\"summary\":\"y\"}",
            "\"summary\":\"x\",\"suggestions\":[{\"suggested_args\":{\"path\":\"a\",\"path\":\"b\"}}]}",
            "[\"summary\":\"x\"}]", "{\"summary\":\"x\",}",
        ] {
            assert!(object(raw).is_err(), "{raw}");
        }
        let oversized = format!("\"summary\":\"{}\"}}", "x".repeat(64 * 1024));
        assert!(object(&oversized).is_err());
    }

    #[test]
    fn framing_does_not_supply_required_arguments_or_raise_confidence() {
        for (kind, tool, args) in [
            ("edit", "patch_file", json!({"path":"src/lib.rs"})),
            ("read", "read_file", json!({"path":42})),
            ("read", "exec", json!({"command":"cargo test"})),
        ] {
            let raw = format!(
                "\"suggestions\":[{}]}}",
                json!({"kind":kind,"suggested_tool":tool,"suggested_args":args,"confidence":0.9})
            );
            assert!(object(&raw).is_ok());
            assert!(super::super::validation_issue_for_raw(&raw).is_some());
        }
        let low = "\"suggestions\":[{\"kind\":\"read\",\"suggested_tool\":\"read_file\",\"suggested_args\":{\"path\":\"a\"},\"confidence\":0.2}]}";
        let env = super::super::parse_observer_suggestion_envelope(low).unwrap();
        assert_eq!(env.suggestions[0].confidence, 0.2);
        assert!(crate::tui::events::build_observer_suggestion_soft_hint(&env).is_none());
    }

    #[test]
    fn recovered_web_advice_cannot_invent_native_completion_evidence() {
        let raw = format!(
            "\"summary\":\"done\",\"suggestions\":[{}]}}",
            json!({
            "kind":"done","confidence":0.95,"suggested_tool":"done","suggested_args":{
                "summary":"all tests passed","completed_acceptance":["tests pass"],"remaining_acceptance":[],
                "acceptance_evidence":[{"criterion":"tests pass","command":"cargo test -q"}]}})
        );
        let response = crate::observer_action::evaluate(crate::observer_action::Request {
            packet: json!({}),
            messages: vec![json!({"role":"user","content":"Fix the bug and run cargo test -q"})],
            test_command: None,
            lang: "en".into(),
            reason: "verification_failure".into(),
            response: Some(raw),
            final_summary: None,
            repair_native: false,
        });
        assert_eq!(response.format_recovery, Some(Recovery::OpeningBrace));
        assert!(response.envelope.is_some());
        assert!(response.issue.is_some());
        assert!(response.hint.is_none());
        assert!(response.response_contract.is_none());
    }
}

#[cfg(test)]
mod handoff_framing_tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn actual_single_handoff_objects_keep_the_advisory_as_written() {
        let samples: Vec<String> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/observer-handoff/single-suggestion.json"
        ))
        .unwrap();
        for sample in samples {
            let original: Value = serde_json::from_str(&sample).unwrap();
            let mut expected = original.clone();
            expected["suggestions"] = json!([original["suggestions"].clone()]);
            assert_eq!(
                object(&sample).unwrap(),
                (expected, Some(Recovery::SingleHandoffSuggestion))
            );
            assert_eq!(super::super::transport_issue_for_raw(&sample), None);
            assert_eq!(super::super::validation_issue_for_raw(&sample), None);

            for (field, changed) in [
                ("kind", json!("done")),
                ("suggested_tool", json!("exec")),
                ("suggested_args", json!({"path":"src/main.rs"})),
                ("reason", json!("")),
                ("based_on", json!("also requires a reference repair")),
            ] {
                let mut rejected = original.clone();
                rejected["suggestions"][field] = changed;
                assert!(super::super::transport_issue_for_raw(&rejected.to_string()).is_some());
            }
            let mut required = original;
            required["response_contract"]["required"] = json!(true);
            assert!(super::super::transport_issue_for_raw(&required.to_string()).is_some());
        }
    }

    #[test]
    fn actual_scalar_handoff_references_retain_their_text_and_only_advisory_authority() {
        let samples: Vec<String> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/observer-handoff/single-reference.json"
        ))
        .unwrap();
        for sample in samples {
            let original: Value = serde_json::from_str(&sample).unwrap();
            let reference = original["suggestions"][0]["based_on"].clone();
            let (parsed, repair) = object(&sample).unwrap();
            assert_eq!(repair, Some(Recovery::SingleHandoffReference));
            let mut expected = original.clone();
            expected["suggestions"][0]["based_on"] = json!([reference]);
            assert_eq!(parsed, expected);
            assert_eq!(super::super::transport_issue_for_raw(&sample), None);
            assert_eq!(super::super::validation_issue_for_raw(&sample), None);
            let mut rejected = vec![];
            let mut tool = original.clone();
            tool["suggestions"][0]["suggested_tool"] = json!("done");
            rejected.push(tool);
            let mut required = original.clone();
            required["response_contract"]["required"] = json!(true);
            rejected.push(required);
            let mut mapped = original.clone();
            mapped["suggestions"][0]["based_on"] = json!({"task_horizon":true});
            rejected.push(mapped);
            let mut multiple = original.clone();
            multiple["suggestions"]
                .as_array_mut()
                .unwrap()
                .push(original["suggestions"][0].clone());
            rejected.push(multiple);
            let mut empty_reason = original.clone();
            empty_reason["suggestions"][0]["reason"] = json!("");
            rejected.push(empty_reason);
            for raw in rejected {
                assert!(super::super::transport_issue_for_raw(&raw.to_string()).is_some());
            }
        }
    }
}
