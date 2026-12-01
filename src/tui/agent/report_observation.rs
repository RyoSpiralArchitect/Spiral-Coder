//! Project a blocked report from the author's prose and the native comparison at that turn.
use super::context_compaction::{output_comparison::OutputComparison, role_memory};
use crate::tui::suggestion::OutputValue;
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
                        || word.parse::<OutputValue>().is_ok()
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
        let separator = |c: char| !c.is_alphanumeric() && c != '_' && c != '-';
        let mut keep = String::new();
        let mut words = Vec::new();
        let mut start = 0;
        let mut pos = 0;
        while pos < authored.len() {
            let tail = &authored[pos..];
            let ch = tail.chars().next().unwrap();
            if ch == '`' {
                let width = tail.bytes().take_while(|&b| b == b'`').count();
                let delimiter = &tail[..width];
                pos += width;
                if let Some((span, _)) = authored[pos..].split_once(delimiter) {
                    // A command is one opaque token. An inline field name, number or
                    // field=value still participates in the surrounding measurement.
                    let code = span.trim();
                    match code.split_once(['=', ':']) {
                        Some((key, value))
                            if self.comparison.fields.contains_key(key.trim())
                                && value.trim().parse::<OutputValue>().is_ok() =>
                        {
                            words.extend([key.trim(), value.trim()])
                        }
                        _ => words.push(code),
                    }
                    pos += span.len() + width;
                }
                continue;
            }
            if !separator(ch) {
                let end = tail.find(separator).unwrap_or(tail.len());
                words.push(&tail[..end]);
                pos += end;
                continue;
            }
            pos += ch.len_utf8();
            if ch == '\n'
                || (matches!(ch, '.' | '!' | '?' | ';')
                    && authored[pos..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace))
            {
                if !discard(&words) {
                    keep.push_str(&authored[start..pos]);
                }
                words.clear();
                start = pos;
            }
        }
        if !discard(&words) {
            keep.push_str(&authored[start..]);
        }
        if keep.len() == authored.len() {
            keep
        } else {
            keep.trim().to_owned()
        }
    }

    fn reports_fields(&self, words: &[&str]) -> bool {
        let scalar = |word: &str| word.parse::<OutputValue>().is_ok();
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
            next.first().is_some_and(|w| scalar(w))
                || (next.len() >= 2
                    && (label(next[0]) || ["is", "was", "equals"].contains(&next[0]))
                    && scalar(next[1]))
                || (words
                    .iter()
                    .any(|w| w.parse().ok() == Some(values.observed))
                    && words.iter().any(|w| w.parse().ok() == Some(values.target)))
        })
    }
}
