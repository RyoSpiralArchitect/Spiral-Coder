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

    pub(super) fn prose(&self, authored: &str) -> String {
        self.without_claims(authored, |words| self.reports_fields(words))
    }

    /// Preserve an instruction's path, command and intended target, which can refer
    /// to a different input. Only standalone numeric claims yield to the receipt.
    pub(super) fn next_steps(&self, authored: &str) -> String {
        self.without_claims(authored, |words| {
            self.reports_fields(words)
                && words.iter().all(|word| {
                    self.comparison.fields.contains_key(*word)
                        || word.parse::<i64>().is_ok()
                        || [
                            "the", "is", "was", "and", "but", "observed", "actual", "expected",
                            "expects", "returned", "returns", "stdout", "versus", "vs", "measured",
                            "value", "values",
                        ]
                        .iter()
                        .any(|w| word.eq_ignore_ascii_case(w))
                })
        })
    }

    fn without_claims(&self, authored: &str, discard: impl Fn(&[&str]) -> bool) -> String {
        let keep_part = |part: &str| {
            // Quoted code can contain precisely the same words as a measurement.
            if part.contains('`') {
                return true;
            }
            let words: Vec<_> = part
                .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
                .filter(|word| !word.is_empty())
                .collect();
            !discard(&words)
        };
        let mut start = 0;
        let mut keep = String::new();
        let mut removed = false;
        let mut quoted = false;
        for (i, ch) in authored.char_indices() {
            let end = i + ch.len_utf8();
            if ch == '`' {
                quoted = !quoted;
            }
            if quoted
                || (ch != '\n'
                    && !(matches!(ch, '.' | '!' | '?' | ';')
                        && authored[end..]
                            .chars()
                            .next()
                            .is_none_or(char::is_whitespace)))
            {
                continue;
            }
            let part = &authored[start..end];
            if keep_part(part) {
                keep.push_str(part);
            } else {
                removed = true;
            }
            start = end;
        }
        let part = &authored[start..];
        if keep_part(part) {
            keep.push_str(part);
        } else {
            removed = true;
        }
        if removed {
            keep.trim().to_owned()
        } else {
            authored.to_owned()
        }
    }

    fn reports_fields(&self, words: &[&str]) -> bool {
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
