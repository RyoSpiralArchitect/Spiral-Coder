//! Attribute a completed one-record experiment to its registered command and native stdout.
use super::{input_probe, Receipt};
use crate::execution_evidence::{exec_cwd, exec_outcome, file_edit_succeeded};
use crate::streaming::ToolCallData;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(crate) const GUIDANCE: &str = "Use the controlled fixture measurement to choose the next source read or edit. Trace a public field that changed and a related field that stayed fixed. Re-run the pending original check after a repair.";

#[derive(Deserialize)]
struct ResultBody {
    control: BTreeMap<String, i64>,
    variant: BTreeMap<String, i64>,
    file: String,
    array: String,
    removed_index: usize,
    records_before: usize,
    records_after: usize,
    other_changed_integers: Vec<ChangedInteger>,
    additional_changes_clipped: bool,
}

#[derive(Deserialize, Serialize)]
struct ChangedInteger {
    pointer: String,
    control: serde_json::Number,
    variant: serde_json::Number,
}

pub(crate) fn capture(
    messages: &[Value],
    call: &ToolCallData,
    root: Option<&str>,
    cwd: &str,
    stdout: &str,
) -> Option<Value> {
    if call.name != "exec" || root != Some(cwd) || !call.arguments.contains(" probe-fixture-input ")
    {
        return None;
    }
    let line = stdout
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("Fixture input probe: ")?;
    if line.len() > 12_288 || line.contains(['\r', '\n']) {
        return None;
    }
    let args: Value = serde_json::from_str(&call.arguments).ok()?;
    let probe = input_probe::project(messages, root)?;
    if args["command"].as_str()? != probe.check.command
        || args
            .get("check_id")
            .is_some_and(|id| id.as_str() != Some(probe.check.id.as_str()))
    {
        return None;
    }
    let data: ResultBody = serde_json::from_str(line).ok()?;
    if data.control != probe.control
        || !data.variant.keys().eq(data.control.keys())
        || data.records_after.checked_add(1) != Some(data.records_before)
        || data.removed_index != data.records_after
        || data.file.is_empty()
        || data.file.len() > 1024
        || data.array.is_empty()
        || data.array.len() > 256
        || data.other_changed_integers.len() > 8
        || !data.other_changed_integers.iter().all(|field| {
            let integer = |v: &serde_json::Number| v.is_i64() || v.is_u64();
            field.pointer.starts_with('/')
                && field.pointer.chars().count() <= 240
                && integer(&field.control)
                && integer(&field.variant)
                && field.control != field.variant
        })
    {
        return None;
    }
    Some(
        json!({"call_id":call.id, "comparison_call_id":probe.comparison_call_id,
        "input_label":probe.input_label, "file":data.file, "array":data.array,
        "records_before":data.records_before,"records_after":data.records_after,
        "control":data.control,"variant":data.variant,"other_changed_integers":data.other_changed_integers,
        "additional_changes_clipped":data.additional_changes_clipped}),
    )
}

// Reconstruct from the paired call and tool output, including transcripts saved before this view.
pub(super) fn latest(task: &[Value], results: &[Receipt<'_>], root: Option<&str>) -> Option<Value> {
    let i = results.iter().rposition(|r| {
        r.call.name == "exec" && r.call.arguments.contains(" probe-fixture-input ")
    })?;
    let r = &results[i];
    let output = r.row["content"].as_str()?;
    if exec_outcome(output) != Some(true) {
        return None;
    }
    let cwd = exec_cwd(output)?;
    let (_, stdout, _) = crate::tui::agent::parse_exec_tool_output_sections(output);
    let mut result = capture(&task[..r.index], &r.call, root, cwd, &stdout)?;
    result["predates_later_work"] = json!(results[i + 1..].iter().any(|r| r.row["content"]
        .as_str()
        .is_some_and(|s| file_edit_succeeded(&r.call.name, s)
            || (r.call.name == "exec" && crate::execution_evidence::exec_may_have_run(s)))));
    Some(result)
}
