//! Attribute a completed one-record experiment to its registered command and native stdout.
use super::{input_probe, Receipt};
use crate::execution_evidence::{exec_cwd, exec_outcome, file_edit_succeeded};
use crate::streaming::ToolCallData;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(crate) const GUIDANCE: &str = "Use the controlled fixture measurement to choose the next source read or edit. Trace a public field that changed and a related field that stayed fixed. Re-run the pending original check after a repair.";

#[derive(Deserialize, Serialize)]
pub(crate) struct ResultBody {
    control: BTreeMap<String, i64>,
    variant: BTreeMap<String, i64>,
    file: String,
    array: String,
    removed_index: usize,
    records_before: usize,
    records_after: usize,
    other_changed_integers: Vec<ChangedInteger>,
    additional_changes_clipped: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    directory_references: Vec<DirectoryReference>,
}

#[derive(Deserialize, Serialize)]
struct ChangedInteger {
    pointer: String,
    control: serde_json::Number,
    variant: serde_json::Number,
}

#[derive(Deserialize, Serialize)]
struct DirectoryReference {
    file: String,
    pointer: String,
    directory: String,
}

impl DirectoryReference {
    fn matches(&self, varied: &str) -> bool {
        let relative = |s: &str| {
            !s.is_empty()
                && s.len() <= 240
                && !s.contains('\\')
                && !s.chars().any(char::is_control)
                && !std::path::Path::new(s).is_absolute()
                && s.split('/').all(|p| !matches!(p, "" | "." | ".."))
        };
        relative(&self.file)
            && self.file != varied
            && self.file.ends_with(".json")
            && relative(&self.directory)
            && varied
                .strip_prefix(&self.directory)
                .is_some_and(|suffix| suffix.starts_with('/'))
            && self.pointer.starts_with('/')
            && self.pointer.len() <= 960
            && self.pointer.chars().count() <= 240
            && !self.pointer.chars().any(char::is_control)
    }
}

fn registered(
    messages: &[Value],
    call: &ToolCallData,
    root: Option<&str>,
    cwd: &str,
) -> Option<input_probe::InputProbe> {
    if call.name != "exec" || root != Some(cwd) || !call.arguments.contains(" probe-fixture-input ")
    {
        return None;
    }
    let args: Value = serde_json::from_str(&call.arguments).ok()?;
    let probe = input_probe::project(messages, root)?;
    (args["command"].as_str()? == probe.check.command
        && args
            .get("check_id")
            .is_none_or(|id| id.as_str() == Some(probe.check.id.as_str())))
    .then_some(probe)
}

impl ResultBody {
    fn from_stdout(stdout: &str) -> Option<Self> {
        let line = stdout
            .trim_end_matches(['\r', '\n'])
            .strip_prefix("Fixture input probe: ")?;
        if line.len() > 12_288 || line.contains(['\r', '\n']) {
            return None;
        }
        serde_json::from_str(line).ok()
    }

    pub(crate) fn attach(self, message: &mut Value) {
        message["recovery_focus"]["fixture_measurement"] = json!(self);
    }

    fn validated(self, probe: &input_probe::InputProbe) -> Option<Self> {
        if self.control != probe.control
            || !self.variant.keys().eq(self.control.keys())
            || self.records_after.checked_add(1) != Some(self.records_before)
            || self.removed_index != self.records_after
            || self.file.is_empty()
            || self.file.len() > 1024
            || self.array.is_empty()
            || self.array.len() > 256
            || self.other_changed_integers.len() > 8
            || self.directory_references.len() > 4
            || !self
                .directory_references
                .iter()
                .all(|r| r.matches(&self.file))
            || !self.other_changed_integers.iter().all(|field| {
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
        Some(self)
    }
}

pub(crate) fn capture(
    messages: &[Value],
    call: &ToolCallData,
    root: Option<&str>,
    cwd: &str,
    stdout: &str,
) -> Option<ResultBody> {
    let probe = registered(messages, call, root, cwd)?;
    ResultBody::from_stdout(stdout)?.validated(&probe)
}

pub(super) fn latest(task: &[Value], results: &[Receipt<'_>], root: Option<&str>) -> Option<Value> {
    let i = results.iter().rposition(|r| {
        r.call.name == "exec" && r.call.arguments.contains(" probe-fixture-input ")
    })?;
    let r = &results[i];
    let output = r.row["content"].as_str()?;
    if exec_outcome(output) != Some(true) {
        return None;
    }
    let probe = registered(&task[..r.index], &r.call, root, exec_cwd(output)?)?;
    let data = match r.row.pointer("/recovery_focus/fixture_measurement") {
        Some(body) => serde_json::from_value::<ResultBody>(body.clone()).ok()?,
        None => {
            // Older transcripts only retained the displayed stdout.
            let (_, stdout, _) = crate::tui::agent::parse_exec_tool_output_sections(output);
            ResultBody::from_stdout(&stdout)?
        }
    }
    .validated(&probe)?;
    let later = &results[i + 1..];
    let tool_rows = task[r.index + 1..]
        .iter()
        .filter(|row| row["role"] == "tool")
        .count();
    // Reused IDs or orphan results cannot prove the workspace stayed unchanged.
    let predates_later_work = tool_rows != later.len()
        || later.iter().any(|r| {
            r.row["content"].as_str().is_none_or(|s| {
                file_edit_succeeded(&r.call.name, s)
                    || (r.call.name == "exec" && crate::execution_evidence::exec_may_have_run(s))
            })
        });
    let mut measurement = json!({"call_id":r.call.id, "comparison_call_id":probe.comparison_call_id,
        "input_label":probe.input_label, "file":data.file, "array":data.array,
        "records_before":data.records_before,"records_after":data.records_after,
        "control":data.control,"variant":data.variant,"other_changed_integers":data.other_changed_integers,
        "additional_changes_clipped":data.additional_changes_clipped,"predates_later_work":predates_later_work});
    if !data.directory_references.is_empty() {
        measurement["directory_references"] = json!(data.directory_references);
    }
    Some(measurement)
}
