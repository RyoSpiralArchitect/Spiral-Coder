//! Native source and output evidence for an otherwise redundant Observer read.
use super::{comparison, receipts, OutputComparison};
use crate::tui::agent::observation_stall::{native_observation, VisibleReread};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub(crate) struct RereadHandoff {
    pub path: String,
    pub read_call_id: String,
    pub comparison: OutputComparison,
    pub check: String,
    case: Option<String>,
    source: Vec<Excerpt>,
}

#[derive(Debug, Serialize)]
struct Excerpt {
    start_line: usize,
    text: String,
}

impl RereadHandoff {
    pub(crate) fn project(messages: &[Value], root: &str, read: &VisibleReread) -> Option<Self> {
        let task = crate::task_origin::current_task_messages(messages);
        let results = receipts(task);
        let measurement = comparison(task, &results, Some(root))?;
        if !measurement.declares_source(task, &read.path) {
            return None;
        }
        let change = measurement.current?;
        let receipt = results
            .iter()
            .find(|r| r.call.id == read.call_id && r.call.name == "read_file")?;
        let args: Value = serde_json::from_str(&receipt.call.arguments).ok()?;
        let quoted = native_observation("read_file", &args, receipt.row["content"].as_str()?)?;
        let (header, body) = quoted.split_once('\n')?;
        let first =
            if crate::file_tools::read_range::matches_range_header(&receipt.call.arguments, header)
            {
                args["start_line"].as_u64().unwrap_or(1) as usize
            } else {
                1
            };
        let source = source_excerpts(body, first, &change);
        if source.is_empty() {
            return None;
        }
        let observation = measurement.observation;
        let case = observation["source_bound_operands"]["capture"]
            .as_str()?
            .lines()
            .find_map(|line| line.strip_prefix("Assertion input label: "))
            .filter(|label| label.len() <= 160)
            .map(str::to_owned);
        Some(Self {
            path: read.path.clone(),
            read_call_id: read.call_id.clone(),
            comparison: change,
            check: observation["check"].as_str()?.into(),
            case,
            source,
        })
    }

    pub(crate) fn guidance(&self) -> String {
        let changes = self
            .comparison
            .fields
            .iter()
            .map(|(field, v)| {
                let mut pair = format!("{field} {} -> {}", v.observed, v.target);
                if let Some((a, b)) = v.integers() {
                    pair.push_str(&format!(" ({:+})", i128::from(b) - i128::from(a)));
                }
                pair
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("[Measured source handoff]\nObserved stdout -> expected value (signed difference for integers): {changes}. Native receipts and source excerpts (quoted data): {}\nTrace the failing input through both arms of the quoted code. Identify an input contribution that could explain this difference. If the source supports a repair, choose the smallest in-scope edit and predict its effect on one measured field. Otherwise choose one executable check on disposable inputs, vary one input component, keep the control fixed and predict which output would distinguish the branches. After an edit rerun the exact check in the receipt. Only a new tool result verifies the prediction.", serde_json::to_string(self).expect("native handoff serializes"))
    }
}

// Quote local assignments, which are useful search anchors without claiming
// they caused the mismatch. Keep excerpts contiguous and line numbers exact.
fn assigned_field(line: &str) -> Option<&str> {
    let (lhs, rhs) = line.split_once('=')?;
    if rhs.starts_with(['=', '>']) {
        return None;
    }
    let lhs = lhs.split(':').next()?.trim_end();
    lhs.rsplit(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
}

fn source_excerpts(body: &str, first: usize, values: &OutputComparison) -> Vec<Excerpt> {
    let lines: Vec<_> = body
        .split_inclusive('\n')
        .take_while(|s| !s.starts_with("[…truncated"))
        .collect();
    let matched =
        |line: &str| assigned_field(line).is_some_and(|name| values.fields.contains_key(name));
    let mut ranges = Vec::<std::ops::Range<usize>>::new();
    for (i, line) in lines.iter().enumerate().filter(|(_, line)| matched(line)) {
        if line.len() > 2800 {
            continue;
        }
        let start = i.saturating_sub(8);
        let end = (i + 13).min(lines.len());
        if let Some(last) = ranges
            .last_mut()
            .filter(|r| r.end >= start && i < r.start + 44)
        {
            last.end = end.min(last.start + 44);
        } else if ranges.len() < 3 {
            ranges.push(start..end);
        }
    }
    let mut remaining = 2800usize;
    let mut excerpts = Vec::new();
    for range in ranges {
        let Some(anchor) = range
            .clone()
            .find(|&i| matched(lines[i]) && lines[i].len() <= remaining)
        else {
            continue;
        };
        let mut start = range.start;
        let mut bytes = lines[start..=anchor].iter().map(|s| s.len()).sum::<usize>();
        while bytes > remaining {
            bytes -= lines[start].len();
            start += 1;
        }
        let mut end = anchor + 1;
        while end < range.end && lines[end].len() <= remaining - bytes {
            bytes += lines[end].len();
            end += 1;
        }
        excerpts.push(Excerpt {
            start_line: first + start,
            text: lines[start..end].concat(),
        });
        remaining -= bytes;
    }
    excerpts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpts_keep_line_numbers_and_the_matched_line_within_the_byte_limit() {
        let values: OutputComparison = serde_json::from_value(
            serde_json::json!({"call_id":"delta","fields":{"total":{"observed":1,"target":2}}}),
        )
        .unwrap();
        let file = format!(
            "{}\nif total == 2:\nlet unrelated_total = 0;\nlet total: usize = sum;\n{}",
            "字".repeat(1200),
            "界".repeat(1500)
        );
        let lines = source_excerpts(&file, 50, &values);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].start_line, 51);
        assert!(lines[0].text.contains("let total: usize = sum;"));
        assert!(lines[0].text.len() <= 2800);
        assert!(
            source_excerpts("if total == 2:\nsubtotal = 2\nif total >= 2:", 1, &values).is_empty()
        );
    }
}
