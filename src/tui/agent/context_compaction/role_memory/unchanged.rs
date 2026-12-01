//! Pair consecutive measurements of one labelled input across edits to one source.
use super::{comparison, edit, receipts, Comparison, Receipt};
use crate::execution_evidence::{exec_cwd, exec_may_have_run, exec_outcome, file_edit_succeeded};
use serde::Serialize;
use serde_json::Value;

pub(crate) const PROBE: &str = "On the next eligible work turn, use one executable test on a disposable copy of this input. Name two plausible sources for a measured field, vary one source while holding the other fixed, and predict what the public output would do under each explanation. Use the existing fixture and invocation when available. Run the original check after a repair.";

#[derive(Serialize)]
pub(super) struct EditBoundary<'a> {
    pub(super) previous_comparison_call_id: &'a str,
    pub(super) edit_call_id: &'a str,
    pub(super) path: String,
    #[serde(skip)]
    pub(super) source_edit_count: usize,
    #[serde(skip)]
    pub(super) documentation_edit_count: usize,
    recheck_call_id: &'a str,
    comparison_call_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    patch_excerpt: Option<String>,
}

// Keep the first changed replacement lines, skipping context shared with the search.
fn patch_excerpt(call: &crate::streaming::ToolCallData) -> Option<String> {
    if call.name != "patch_file" {
        return None;
    }
    let args: Value = serde_json::from_str(&call.arguments).ok()?;
    let old = args["search"].as_str()?;
    let new = args["replace"].as_str()?;
    let common = old
        .lines()
        .zip(new.lines())
        .take_while(|(a, b)| a == b)
        .count();
    let added = new
        .lines()
        .skip(common)
        .take(6)
        .collect::<Vec<_>>()
        .join("\n");
    (!added.trim().is_empty()).then(|| crate::tui::agent::truncate_output(&added, 320))
}

pub(super) fn project<'a>(
    task: &[Value],
    results: &'a [Receipt<'_>],
    frame: &Comparison,
) -> Option<EditBoundary<'a>> {
    let boundary = interval(task, results, frame)?;
    (boundary.source_edit_count == 1 && boundary.documentation_edit_count == 0).then_some(boundary)
}

// The last edit is individually attributable only when the interval has one edit.
pub(super) fn interval<'a>(
    task: &[Value],
    results: &'a [Receipt<'_>],
    frame: &Comparison,
) -> Option<EditBoundary<'a>> {
    let delta = frame.current.as_ref()?;
    let obs = &frame.observation;
    let capture = obs["source_bound_operands"]["capture"].as_str()?;
    if !capture.lines().any(|l| {
        l.strip_prefix("Assertion input label: ")
            .is_some_and(|s| !s.trim().is_empty())
    }) {
        return None;
    }
    let new_idx = results.iter().rposition(|r| r.call.id == delta.call_id)?;
    let new = &results[new_idx];
    let checkpoint = task[..new.index]
        .iter()
        .rposition(|r| r["role"] == "tool" && r.pointer("/recovery_focus/comparison").is_some())?;
    let old_idx = results[..new_idx]
        .iter()
        .rposition(|r| r.index == checkpoint)?;
    let between = &results[old_idx + 1..new_idx];
    if between.len()
        != task[checkpoint + 1..new.index]
            .iter()
            .filter(|r| r["role"] == "tool")
            .count()
    {
        return None;
    }
    let cwd = exec_cwd(new.row["content"].as_str()?)?;
    let check = obs["check"].as_str()?;
    let failure_id = obs["failure_call_id"].as_str()?;
    let recheck = between.iter().find(|r| r.call.id == failure_id)?;
    let mut edited = None;
    let contract =
        crate::tui::agent::requirement_proof::parse(crate::task_origin::root_user_text(task))
            .ok()??;
    let mut source_edit_count = 0;
    let mut documentation_edit_count = 0;
    for receipt in between {
        let output = receipt.row["content"].as_str()?;
        if file_edit_succeeded(&receipt.call.name, output) {
            let path = edit(receipt)?["path"].as_str()?.to_owned();
            if receipt.index >= recheck.index {
                return None;
            }
            if contract.declares_only_markdown_document(&path) {
                documentation_edit_count += 1;
                continue;
            }
            if edited
                .as_ref()
                .is_some_and(|(_, prior_path)| prior_path != &path)
                || !contract.has_source_for_baseline(&path, check)
            {
                return None;
            }
            source_edit_count += 1;
            edited = Some((receipt, path));
        } else if receipt.call.name == "exec" && exec_may_have_run(output) {
            let command = crate::tui::agent::parse_exec_command_from_args(&receipt.call.arguments)?;
            if command == check && exec_cwd(output) == Some(cwd) {
                if exec_outcome(output) != Some(false) {
                    return None;
                }
            } else if crate::tui::agent::exec_may_mutate_for_evaluation(&command, Some(check)) {
                return None;
            }
        }
    }
    let (edited, path) = edited?;
    let prior = comparison(&task[..=checkpoint], &results[..=old_idx], Some(cwd))?;
    if prior.current?.fields != delta.fields
        || prior.observation["check"] != obs["check"]
        || prior.observation["source_bound_operands"]["capture"] != capture
        || prior.observation["assertion_from_source"] != obs["assertion_from_source"]
        || prior.assertion_site.as_ref()? != frame.assertion_site.as_ref()?
    {
        return None;
    }
    Some(EditBoundary {
        previous_comparison_call_id: &results[old_idx].call.id,
        edit_call_id: &edited.call.id,
        path,
        recheck_call_id: &recheck.call.id,
        comparison_call_id: &new.call.id,
        source_edit_count,
        documentation_edit_count,
        patch_excerpt: (source_edit_count == 1 && documentation_edit_count == 0)
            .then(|| patch_excerpt(&edited.call))
            .flatten(),
    })
}

pub(crate) fn forwarded_probe(messages: &[Value], root: Option<&str>) -> Option<String> {
    let task = crate::task_origin::current_task_messages(messages);
    task.iter()
        .rev()
        .filter(|r| r.pointer("/recovery_focus/comparison").is_some())
        .nth(1)?;
    let results = receipts(task);
    let frame = comparison(task, &results, root)?;
    let unchanged = project(task, &results, &frame)?;
    Some(format!(
        "After edit {} to {}, comparisons {} and {} still measured {}. {PROBE}",
        unchanged.edit_call_id,
        unchanged.path,
        unchanged.previous_comparison_call_id,
        unchanged.comparison_call_id,
        frame.current?.field_values()
    ))
}
