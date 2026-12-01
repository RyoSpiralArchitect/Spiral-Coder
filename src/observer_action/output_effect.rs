//! Validate a proposed public-output change against the current native
//! comparison. Only the post-edit check can establish what the edit did.
use crate::tui::agent::{
    context_compaction::{output_comparison::OutputComparison, role_memory},
    task_obligations::TaskObligations,
};
use crate::tui::suggestion::{ObserverSuggestion, ObserverSuggestionKind};
use serde_json::Value;

pub(super) fn issue(
    action: &ObserverSuggestion,
    messages: &[Value],
    root: Option<&str>,
    obligations: &TaskObligations,
) -> Option<String> {
    if action.kind != ObserverSuggestionKind::Edit {
        return None;
    }
    let args = &action.suggested_args;
    let path = crate::task_scope::relative_path(args["path"].as_str()?, root)?;
    let identical = action.suggested_tool.as_deref() == Some("patch_file")
        && args["search"]
            .as_str()
            .is_some_and(|before| Some(before) == args["replace"].as_str());
    let comparison = role_memory::edit_comparison(messages, root, &path);
    let Some((comparison, declared_source)) = comparison else {
        if identical {
            return Some("This patch has identical search and replacement text. Choose a changed edit or a diagnostic observation.".into());
        }
        return action.output_effect.as_ref().map(|_| "This edit prediction has no current native output comparison in this workspace. Refresh the observation or re-evaluate the edit without citing the stale prediction.".into());
    };
    let source_read = args["search"].as_str().is_some_and(|search| {
        obligations
            .diagnostic_followup
            .as_ref()
            .is_some_and(|f| f.observed_source_fragment(&path, search))
    });
    validate(
        action,
        &comparison,
        source_read || declared_source,
        identical,
    )
}

fn validate(
    action: &ObserverSuggestion,
    comparison: &OutputComparison,
    source: bool,
    identical: bool,
) -> Option<String> {
    let mentions = |field: &str| {
        std::iter::once(action.reason.as_str())
            .chain(
                ["search", "replace", "diff", "content", "json_pointer"]
                    .iter()
                    .filter_map(|k| action.suggested_args[*k].as_str()),
            )
            .any(|s| {
                s.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| word == field)
            })
    };
    let related = source && comparison.fields.keys().any(|field| mentions(field));
    if !identical && !related && action.output_effect.is_none() {
        return None;
    }
    let effect = action.output_effect.as_ref();
    if !identical
        && effect.is_some_and(|e| {
            e.comparison_call_id == comparison.call_id
                && (!related || mentions(&e.field))
                && comparison
                    .fields
                    .get(&e.field)
                    .is_some_and(|f| e.observed == f.observed && f.advances_to(e.predicted))
        })
    {
        return None;
    }
    let pairs = comparison
        .fields
        .iter()
        .map(|(key, f)| format!("{key} {} -> {}", f.observed, f.target))
        .collect::<Vec<_>>()
        .join(", ");
    let problem = if identical {
        "The proposed patch has identical search and replacement text."
    } else {
        "The edit needs a prediction grounded in the current failing case."
    };
    Some(format!("{problem} Comparison {} (public stdout -> comparison target): {pairs}. For the field this edit changes, provide suggestions[0].output_effect with comparison_call_id, field, observed and predicted. Trace the failing input through the edited branch and predict a value toward the target. A diagnostic read or clarification can identify the missing branch.", comparison.call_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn predictions_require_the_observed_field_and_a_change_in_the_measured_direction() {
        let comparison: OutputComparison = serde_json::from_value(json!({
            "call_id":"cmp", "fields":{"total":{"observed":2,"target":5},"remaining":{"observed":8,"target":5}}
        })).unwrap();
        let edit: ObserverSuggestion = serde_json::from_value(json!({"kind":"edit",
            "suggested_tool":"patch_file","suggested_args":{"path":"src/count.rs","search":"old","replace":"new"},
            "reason":"Change total for the observed input."})).unwrap();
        let run = |field, observed, predicted, id, identical| {
            let mut proposal = edit.clone();
            proposal.output_effect = Some(crate::tui::suggestion::OutputPrediction {
                comparison_call_id: String::from(id),
                field: String::from(field),
                observed: crate::tui::suggestion::OutputValue::Integer(observed),
                predicted: crate::tui::suggestion::OutputValue::Integer(predicted),
            });
            validate(&proposal, &comparison, true, identical)
        };
        assert!(validate(&edit, &comparison, true, false).is_some());
        assert!(validate(&edit, &comparison, false, false).is_none());
        assert!(run("total", 2, 3, "cmp", false).is_none());
        assert!(run("total", 2, 5, "cmp", false).is_none());
        for (name, from, to, id, identical) in [
            ("total", 5, 2, "cmp", false),
            ("total", 2, 2, "cmp", false),
            ("total", 2, 1, "cmp", false),
            ("total", 2, 6, "cmp", false),
            ("total", 2, 5, "old", false),
            ("total", 2, 5, "cmp", true),
            ("missing", 2, 5, "cmp", false),
            ("remaining", 8, 5, "cmp", false),
        ] {
            assert!(run(name, from, to, id, identical).is_some());
        }
        let mut down = edit;
        down.reason = "Reduce remaining".into();
        down.output_effect = Some(crate::tui::suggestion::OutputPrediction {
            comparison_call_id: "cmp".into(),
            field: "remaining".into(),
            observed: crate::tui::suggestion::OutputValue::Integer(8),
            predicted: crate::tui::suggestion::OutputValue::Integer(6),
        });
        assert!(validate(&down, &comparison, true, false).is_none());
    }
}
