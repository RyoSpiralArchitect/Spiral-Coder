//! Project a blocked report from the author's prose and the native comparison at that turn.
use super::context_compaction::{output_comparison::OutputComparison, role_memory};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub(super) struct ReportObservation {
    #[serde(flatten)]
    comparison: OutputComparison,
    current_at_report: bool,
}

impl ReportObservation {
    pub(super) fn from_messages(messages: &[Value], root: Option<&str>) -> Option<Self> {
        let (comparison, current_at_report) = role_memory::measured_read_output(messages, root)?;
        Some(Self {
            comparison,
            current_at_report,
        })
    }

    pub(super) fn render(&self) -> String {
        let timing = if self.current_at_report {
            "At the latest measured check"
        } else {
            "Historical measurement; the current output has not been remeasured against this assertion"
        };
        format!(
            "{timing} (comparison {}): {}",
            self.comparison.call_id,
            self.comparison.field_values()
        )
    }

    // Remove only sentences which state apparent measurements of these named fields.
    // Preserve paths, commands, other blockers and the original tool arguments.
    pub(super) fn prose(&self, authored: &str) -> String {
        let mut start = 0;
        let mut keep = String::new();
        let mut removed = false;
        for (i, ch) in authored.char_indices() {
            let end = i + ch.len_utf8();
            if ch != '\n'
                && !(matches!(ch, '.' | '!' | '?' | ';')
                    && authored[end..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace))
            {
                continue;
            }
            let part = &authored[start..end];
            if self.reports_fields(part) {
                removed = true;
            } else {
                keep.push_str(part);
            }
            start = end;
        }
        let part = &authored[start..];
        if self.reports_fields(part) {
            removed = true;
        } else {
            keep.push_str(part);
        }
        if removed {
            keep.trim().to_owned()
        } else {
            authored.to_owned()
        }
    }

    fn reports_fields(&self, s: &str) -> bool {
        let words: Vec<_> = s
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
            .filter(|word| !word.is_empty())
            .collect();
        let number = |word: &str| word.parse::<i64>().is_ok();
        let label = |word: &str| {
            [
                "observed", "actual", "expected", "expects", "returned", "returns", "stdout",
                "versus", "measured",
            ]
            .iter()
            .any(|v| word.eq_ignore_ascii_case(v))
        };
        if !words.iter().any(|w| label(w)) {
            return false;
        }
        words.iter().enumerate().any(|(i, name)| {
            let Some(values) = self.comparison.fields.get(*name) else {
                return false;
            };
            let next = &words[i + 1..];
            next.first().is_some_and(|w| number(w))
                || (next.len() >= 2
                    && (label(next[0]) || ["is", "was", "equals"].contains(&next[0]))
                    && number(next[1]))
                || (words
                    .iter()
                    .any(|w| w.parse().ok() == Some(values.observed))
                    && words.iter().any(|w| w.parse().ok() == Some(values.target)))
        })
    }
}
