//! Validate proposed replay cases independently of the rest of their file.
use super::{case_messages, resolve_selector_and_reason, validate_case, TuiReplayCase};
use anyhow::{Context, Result};
use serde_json::{json, Value};

pub(crate) fn is_replay_spec(path: &str) -> bool {
    path.rsplit(['/', '\\']).next() == Some("tui_replay.json")
}

/// Check the appended row in memory even when the retained file read is partial.
/// The actual edit and replay tools remain responsible for file-wide checks.
pub(crate) fn case_append_preflight(path: &str, args: &Value) -> Option<Value> {
    if !is_replay_spec(path) || args["json_pointer"].as_str()? != "/cases/-" {
        return None;
    }
    let raw = args["json_value"].as_str()?;
    Some(match validate_new_case(raw) {
        Ok(()) => json!({"status":"target_resolved","scope":"proposed_case_only"}),
        Err(error) => {
            let reason = error.to_string();
            let detail: String = reason
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(220)
                .collect();
            json!({
                "status":"invalid_case_input",
                "scope":"proposed_case_only",
                "detail":detail,
                "target_requirement":"Provide a failure-like assistant reply in top-level coder_messages. Without a selector, use it as the last nonempty assistant reply. A selector must point to a failure-like assistant reply; checks cannot select the target."
            })
        }
    })
}

fn validate_new_case(raw: &str) -> Result<()> {
    // Structured patching parses the supplied value before saving the file.
    let value: Value = serde_json::from_str(raw).context("invalid json_value")?;
    let case: TuiReplayCase = serde_json::from_value(value)?;
    validate_case(&case)?;
    resolve_selector_and_reason(&case_messages(&case), &case)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_coder_target_in_an_appended_case_without_reading_the_spec() {
        let path = ".spiral-coder/tui_replay.json";
        let mut case = json!({
            "id":"observer-range-tail",
            "prompt":"Ask the Observer to advise reading a bounded range.",
            "observer_response":{"summary":"Read the range."},
            "checks":[{"kind":"target_message_contains","value":"coder-1"}]
        });
        let preflight = |case: &Value| {
            let args = json!({"json_pointer":"/cases/-","json_value":case.to_string()});
            case_append_preflight(path, &args).unwrap()
        };
        let missing = preflight(&case);
        assert_eq!(missing["status"], "invalid_case_input");
        assert!(missing["detail"]
            .as_str()
            .unwrap()
            .contains("could not infer a stuck target"));
        case["coder_messages"] = json!([
            {"role":"user","content":"Read the range."},
            {"role":"assistant","content":"[GOVERNOR BLOCK]\nNeed the bounded range."},
            {"role":"assistant","content":"Continuing normally"}
        ]);
        assert_eq!(preflight(&case)["status"], "invalid_case_input");
        case["selector"] = json!("msg:coder-1");
        assert_eq!(
            preflight(&case),
            json!({"status":"target_resolved","scope":"proposed_case_only"})
        );
        case["selector"] = json!("msg:coder-0");
        assert!(preflight(&case)["detail"]
            .as_str()
            .unwrap()
            .contains("not a completed coder assistant message"));
        assert!(case_append_preflight(
            "fixtures/other.json",
            &json!({"json_pointer":"/cases/-","json_value":"{}"})
        )
        .is_none());
        assert!(case_append_preflight(
            path,
            &json!({"json_pointer":"/cases/0/tags/-","json_value":"{}"})
        )
        .is_none());
    }
}
