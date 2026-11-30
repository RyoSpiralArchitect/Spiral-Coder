//! Bind the explanation accompanying a read to the measured operands. A
//! valid read can still run when the Observer's interpretation is unreliable.
use crate::tui::agent::context_compaction::{output_comparison::OutputComparison, role_memory};
use crate::tui::suggestion::{self, ObserverSuggestionEnvelope};
use serde_json::Value;

fn cites_output(text: &str, comparison: &OutputComparison) -> bool {
    let words: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|word| !word.is_empty())
        .collect();
    let numbers: Vec<i64> = words.iter().filter_map(|w| w.parse().ok()).collect();
    if numbers.is_empty() {
        return false;
    }
    let named = words.iter().any(|w| comparison.fields.contains_key(*w));
    let compares = words.iter().any(|w| {
        [
            "actual", "observed", "expected", "target", "stdout", "versus", "vs",
        ]
        .iter()
        .any(|label| w.eq_ignore_ascii_case(label))
    });
    let field_value = words
        .windows(2)
        .any(|w| comparison.fields.contains_key(w[0]) && w[1].parse::<i64>().is_ok());
    let stated_value = words.windows(3).any(|w| {
        comparison.fields.contains_key(w[0])
            && ["is", "was", "returned", "equals"]
                .iter()
                .any(|word| w[1].eq_ignore_ascii_case(word))
            && w[2].parse::<i64>().is_ok()
    });
    field_value
        || stated_value
        || compares
            && (named
                || comparison
                    .fields
                    .values()
                    .any(|f| numbers.contains(&f.observed) && numbers.contains(&f.target)))
}

pub(super) fn ground(env: &mut ObserverSuggestionEnvelope, messages: &[Value], root: Option<&str>) {
    let Some(primary) = suggestion::primary_suggestion(env) else {
        return;
    };
    if !matches!(
        primary.suggested_tool.as_deref(),
        Some("read_file" | "search_files" | "glob" | "list_dir")
    ) {
        return;
    }
    let prose = [
        primary.reason.as_str(),
        &env.summary,
        &env.primary_blocker,
        &env.why_this_first,
        &env.fallback,
        &env.quickest_check,
        &env.response_contract.note,
    ];
    if !prose.iter().any(|s| s.bytes().any(|b| b.is_ascii_digit())) {
        return;
    }
    let Some((comparison, current)) = role_memory::measured_read_output(messages, root) else {
        return;
    };
    if !prose.iter().any(|text| cites_output(text, &comparison)) {
        return;
    }
    let fields = comparison
        .fields
        .iter()
        .map(|(name, f)| format!("{name} observed={} expected={}", f.observed, f.target))
        .collect::<Vec<_>>()
        .join(", ");
    let timing = if current {
        "Trace the failing input through the selected code before choosing an edit."
    } else {
        "This capture predates subsequent work. Measure the current output before choosing an edit."
    };
    env.summary =
        "Inspect the proposed target to locate the branch responsible for the public output."
            .into();
    env.suggestions[0].reason = format!("Runtime measurement from {} (observed stdout, expected assertion operand): {fields}. {timing}", comparison.call_id);
    // These fields are also rendered into the forwarded route and response
    // contract. Mixed prose can repeat the same diagnosis without numbers.
    if cites_output(&env.primary_blocker, &comparison) {
        env.primary_blocker.clear();
    }
    env.why_this_first.clear();
    env.fallback.clear();
    env.quickest_check.clear();
    env.response_contract.note.clear();
}
