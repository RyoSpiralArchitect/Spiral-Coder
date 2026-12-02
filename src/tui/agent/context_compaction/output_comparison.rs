//! Integer and null leaves from a complete, source-bound unittest difference. Names
//! identify changed lines in this capture, not paths in the entire JSON object.
use crate::tui::suggestion::OutputValue;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct FieldChange {
    pub observed: OutputValue,
    pub target: OutputValue,
}

impl FieldChange {
    pub(crate) fn integers(&self) -> Option<(i64, i64)> {
        match (self.observed, self.target) {
            (OutputValue::Integer(observed), OutputValue::Integer(target)) => {
                Some((observed, target))
            }
            _ => None,
        }
    }

    pub(crate) fn advances_to(&self, predicted: OutputValue) -> bool {
        if predicted == self.target {
            return true;
        }
        matches!((self.integers(), predicted), (Some((a, b)), OutputValue::Integer(n))
            if n != a && (a.min(b)..=a.max(b)).contains(&n))
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct OutputComparison {
    pub call_id: String,
    pub fields: BTreeMap<String, FieldChange>,
}

fn scalar_line(line: &str) -> Option<(&str, &str, OutputValue, &str)> {
    let text = line.trim_start_matches(' ');
    let text = text
        .strip_prefix('{')
        .map_or(text, |entry| entry.trim_start_matches(' '));
    let prefix = &line[..line.len() - text.len()];
    let quote = text.chars().next().filter(|q| matches!(q, '\'' | '"'))?;
    let (field, rest) = text[1..].split_once(quote)?;
    if field.is_empty()
        || field.len() > 64
        || !field
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return None;
    }
    let rest = rest.strip_prefix(':')?.trim_start();
    let scalar = rest.trim_end_matches([',', '}', ']']);
    Some((prefix, field, scalar.parse().ok()?, &rest[scalar.len()..]))
}

impl OutputComparison {
    pub(crate) fn field_values(&self) -> String {
        self.fields
            .iter()
            .map(|(name, f)| format!("{name} observed={} expected={}", f.observed, f.target))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(super) fn from_binding(call_id: &str, binding: &Value) -> Option<Self> {
        let output = &binding["stdout_operand"];
        if !output["expression"].as_str()?.starts_with("json.loads(") {
            return None;
        }
        let observed = output["changed_lines"].as_array()?;
        let targets = binding["compared_with"]["changed_lines"].as_array()?;
        if observed.is_empty() || observed.len() != targets.len() {
            return None;
        }
        let mut fields = BTreeMap::new();
        for (left, right) in observed.iter().zip(targets) {
            let (indent, field, observed, suffix) = scalar_line(left.as_str()?)?;
            let (other_indent, other_field, target, other_suffix) = scalar_line(right.as_str()?)?;
            if (indent, field, suffix) != (other_indent, other_field, other_suffix)
                || observed == target
                || fields
                    .insert(field.to_owned(), FieldChange { observed, target })
                    .is_some()
            {
                return None;
            }
        }
        Some(Self {
            call_id: call_id.to_owned(),
            fields,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_prediction_requires_both_explicit_operands_including_null() {
        use crate::tui::suggestion::OutputPrediction;
        let row = json!({"comparison_call_id":"c","field":"n","observed":1,"predicted":null});
        assert_eq!(
            serde_json::from_value::<OutputPrediction>(row.clone())
                .unwrap()
                .predicted,
            OutputValue::Null
        );
        for key in ["observed", "predicted"] {
            let mut missing = row.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(
                serde_json::from_value::<OutputPrediction>(missing).is_err(),
                "{key}"
            );
        }
    }

    #[test]
    fn only_aligned_unclipped_unique_scalar_rows_bind() {
        let read = |first: &[&str], second: &[&str]| {
            OutputComparison::from_binding(
                "call",
                &json!({
                    "stdout_operand":{"expression":"json.loads(result.stdout)","changed_lines":first},
                    "compared_with":{"changed_lines":second}
                }),
            )
        };
        let c = read(&["  'x': -5,", "  'y': 8},"], &["  'x': 5,", "  'y': 3},"]).unwrap();
        assert_eq!(
            json!(c.fields),
            json!({"x":{"observed":-5,"target":5},"y":{"observed":8,"target":3}})
        );
        assert!(read(&["{'value': 12}"], &["{'value': 10}"]).is_some());
        let nullable = read(&["'x': 0,", "'y': None}"], &["'x': None,", "'y': 3}"]).unwrap();
        assert_eq!(
            json!(nullable.fields),
            json!({"x":{"observed":0,"target":null},"y":{"observed":null,"target":3}})
        );
        assert!(nullable.fields["x"].advances_to(OutputValue::Null));
        assert!(!nullable.fields["x"].advances_to(OutputValue::Integer(1)));
        assert!(!nullable.fields["y"].advances_to(OutputValue::Integer(0)));
        assert!(nullable.fields["y"].advances_to(OutputValue::Integer(3)));
        for (a, b) in [
            (vec![" 'x': 2,"], vec!["  'x': 3,"]),
            (vec!["'x': 2,"], vec!["'y': 3,"]),
            (vec!["'x': 2,", "'x': 4,"], vec!["'x': 3,", "'x': 5,"]),
            (vec!["'x': 2, [operand clipped]"], vec!["'x': 3,"]),
            (vec!["'x': 2.0,"], vec!["'x': 3,"]),
            (vec!["'x': 'None',"], vec!["'x': 3,"]),
            (vec!["'x': None,"], vec!["'x': None,"]),
            (vec!["'x': 2,"], vec!["'x': 2,"]),
            (vec!["'x': 2,"], vec!["'x': 3,", "'y': 4,"]),
        ] {
            assert!(read(&a, &b).is_none());
        }
    }
}
