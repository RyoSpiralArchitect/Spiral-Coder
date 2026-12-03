//! Resume a Coder-authored literal patch after the diagnosis that held it.
//! The transcript owns the proposal. Only a new, ordinarily governed call can write.
use super::{eligible_target, full_read, take_exchange, Exchange};
use crate::execution_evidence::{auto_test_outcome, AutoTestOutcome};
use crate::file_tools::read_range::{bounded_workspace_text, matches_range_header, ReadRequest};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

const FILE_LIMIT: u64 = 512 * 1024;

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Patch {
    path: String,
    search: String,
    replace: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct NextAction {
    proposal_call_id: String,
    failed_check: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    confirming_read_call_id: Option<String>,
    suggested_tool: &'static str,
    suggested_args: Value,
    instruction: &'static str,
}

struct History<'a> {
    failure: Exchange<'a>,
    proposal: Exchange<'a>,
    read: Option<Exchange<'a>>,
    patch: Patch,
    check: String,
}

fn observation(tool: &str) -> bool {
    matches!(tool, "read_file" | "search_files" | "glob" | "list_dir")
}

fn held(output: &str) -> bool {
    output.starts_with("GOVERNOR BLOCKED\ncwd: ")
        && output
            .split_once("\n\n")
            .is_some_and(|(_, s)| s.starts_with("[Recovery Gate] stage=diagnose\n"))
}

fn held_patch(event: &Exchange<'_>) -> Option<Patch> {
    (event.name == "patch_file"
        && held(event.output)
        && event.args.len() <= 4608
        && event.output.ends_with(&format!(
            "\n\ntool:\npatch_file\narguments:\n{}",
            event.args
        )))
    .then(|| serde_json::from_str(event.args).ok())
    .flatten()
}

fn history(messages: &[Value]) -> Option<History<'_>> {
    let mut remaining = crate::task_origin::current_task_messages(messages);
    let suffix = remaining;
    let mut proposal = loop {
        let event = take_exchange(&mut remaining)?;
        if !observation(event.name) {
            break event;
        }
        if !event.output.starts_with('[') {
            return None;
        }
    };
    let patch = held_patch(&proposal)?;
    let latest_hold = proposal.id;
    if !patch.eligible(crate::task_origin::root_user_text(messages)) {
        return None;
    }
    let failure = loop {
        let event = take_exchange(&mut remaining)?;
        // Retain the original idea if the Coder resubmits it before reading.
        // A different refusal or a different cwd interrupts this chain.
        if event.id != proposal.id
            && held_patch(&event).as_ref() == Some(&patch)
            && crate::execution_evidence::exec_cwd(event.output)
                == crate::execution_evidence::exec_cwd(proposal.output)
        {
            proposal = event;
            continue;
        }
        if !observation(event.name) {
            break event;
        }
        if !event.output.starts_with('[') {
            return None;
        }
    };
    let focus = super::recovery_focus::native_snapshot(failure.result)?;
    let check = focus.pending_check()?.to_owned();
    let failed_edit = auto_test_outcome(failure.name, failure.output) == AutoTestOutcome::Failed
        && serde_json::from_str::<Value>(failure.args).ok()?["path"] == patch.path;
    let failed_exec = failure.name == "exec"
        && crate::execution_evidence::exec_outcome(failure.output) == Some(false)
        && serde_json::from_str::<Value>(failure.args).ok()?["command"] == check
        && focus
            .required_read()
            .is_some_and(|read| read.path == patch.path)
        && crate::execution_evidence::exec_cwd(failure.output)
            == crate::execution_evidence::exec_cwd(proposal.output);
    if failure.id == proposal.id
        || !(failed_edit || failed_exec)
        || focus.required_read().is_some_and(|r| r.path != patch.path)
    {
        return None;
    }
    let mut after = suffix;
    let read = loop {
        let event = take_exchange(&mut after)?;
        if event.id == latest_hold {
            break None;
        }
        if event.name == "read_file"
            && serde_json::from_str::<ReadRequest>(event.args).ok()?.path == patch.path
        {
            break Some(event);
        }
    };
    Some(History {
        failure,
        proposal,
        read,
        patch,
        check,
    })
}

// Protect the latest barrier and its predecessor. Dropping an intervening
// command before a held proposal could falsely reconnect it to an old failure.
pub(in crate::tui::agent) fn protected_ids(messages: &[Value]) -> Vec<String> {
    let task = crate::task_origin::current_task_messages(messages);
    let Some(index) = task
        .iter()
        .rposition(|m| m["role"] == "tool" && m["content"].as_str().is_some_and(held))
    else {
        return Vec::new();
    };
    let mut ids: Vec<_> = task
        .iter()
        .rev()
        .filter(|m| m["role"] == "assistant")
        .filter_map(|m| m["tool_calls"].as_array())
        .filter(|calls| {
            calls
                .iter()
                .any(|c| !c["function"]["name"].as_str().is_some_and(observation))
        })
        .take(2)
        .flatten()
        .filter_map(|c| c["id"].as_str().map(str::to_owned))
        .collect();
    // Blocked results stay in the window. Keep the preceding actual barrier
    // even if several identical refusals sit between it and the latest hold.
    let mut prior = &task[..index.saturating_sub(1)];
    while let Some(e) = take_exchange(&mut prior) {
        if !observation(e.name) && !held(e.output) {
            ids.push(e.id.to_owned());
            break;
        }
    }
    if let Some(h) = history(task) {
        ids.push(h.failure.id.to_owned());
        ids.extend(h.read.map(|r| r.id.to_owned()));
    }
    ids
}

#[cfg(test)]
pub(in crate::tui::agent) fn retained_read(messages: &[Value]) -> Option<String> {
    let read = history(messages)?.read?;
    (read.output.len() <= 32 * 1024).then(|| read.id.to_owned())
}

fn confirmed(read: &Exchange<'_>, patch: &Patch, source: &str, first: usize, last: usize) -> bool {
    if full_read(read, &patch.path) == Some(source) {
        return true;
    }
    let Some((header, body)) = read.output.split_once('\n') else {
        return false;
    };
    let Some((start, end)) = serde_json::from_str::<ReadRequest>(read.args)
        .ok()
        .and_then(|r| r.bounds().ok())
    else {
        return false;
    };
    start <= first
        && last <= end
        && matches_range_header(read.args, header)
        && !header.contains(" [pruned ")
        && source
            .split_inclusive('\n')
            .skip(start - 1)
            .take(end - start + 1)
            .eq(body.split_inclusive('\n'))
}

impl Patch {
    fn eligible(&self, task: &str) -> bool {
        !self.search.trim().is_empty()
            && self.search != self.replace
            && self.search.len() + self.replace.len() <= 4096
            && eligible_target(task, &self.path)
    }

    fn anchor_lines(&self, source: &str) -> Option<(usize, usize)> {
        let at = source.find(&self.search)?;
        // A repeated byte range can overlap itself (two copies of a row in
        // three identical rows). Both ends must locate the same occurrence.
        if source.rfind(&self.search)? != at {
            return None;
        }
        let first = source[..at].bytes().filter(|b| *b == b'\n').count() + 1;
        let last = first
            + self
                .search
                .strip_suffix('\n')
                .unwrap_or(&self.search)
                .bytes()
                .filter(|b| *b == b'\n')
                .count();
        if source
            .split_inclusive('\n')
            .skip(first - 1)
            .take(last - first + 1)
            .flat_map(str::chars)
            .nth(crate::file_tools::MAX_READ_CHARS)
            .is_some()
        {
            return None;
        }
        ReadRequest {
            path: self.path.clone(),
            start_line: Some(first),
            end_line: Some(last),
        }
        .bounds()
        .ok()
    }

    fn read_args(&self, first: usize, last: usize) -> Value {
        json!({"path": self.path, "start_line":first, "end_line":last})
    }
}

/// Locate the rejected literal proposal for a new read. This hint never
/// supplies a read receipt or marks the failed check as resolved.
pub(in crate::tui::agent) fn evidence_read(
    call: &crate::streaming::ToolCallData,
    task: &str,
    workspace: &str,
) -> Option<Value> {
    if call.name != "patch_file" || call.arguments.len() > 4608 {
        return None;
    }
    let patch: Patch = serde_json::from_str(&call.arguments).ok()?;
    if !patch.eligible(task) {
        return None;
    }
    let root = Path::new(workspace).canonicalize().ok()?;
    let source = bounded_workspace_text(&root, &patch.path, FILE_LIMIT)?;
    let (first, last) = patch.anchor_lines(&source)?;
    Some(patch.read_args(first, last))
}

pub(in crate::tui::agent) fn read_hint(args: &Value) -> String {
    format!("\n\nThe failure location has been read. Your proposed patch currently has one matching source block. Inspect it with read_file using {args}. Use the returned source to correct the evidence for a new edit, then rerun the failed check.")
}

/// A diagnostic-only boundary for an accepted incomplete report. It neither
/// admits the patch nor changes edit, verification or completion evidence.
pub(crate) fn blocked_patch_read(
    messages: &[Value],
    workspace: &str,
    prior_calls: &std::collections::BTreeSet<String>,
) -> Option<String> {
    confirmed_blocked_patch(messages, workspace, prior_calls).map(|(_, read)| read.id.to_owned())
}

fn confirmed_blocked_patch<'a>(
    messages: &'a [Value],
    workspace: &str,
    prior_calls: &std::collections::BTreeSet<String>,
) -> Option<(Patch, Exchange<'a>)> {
    let task = crate::task_origin::current_task_messages(messages);
    let mut history = task;
    let report = take_exchange(&mut history)?;
    if !super::super::blocked_report::is_accepted_closeout(task, history.len()) {
        return None;
    }
    let read = take_exchange(&mut history)?;
    let held = take_exchange(&mut history)?;
    let failure = take_exchange(&mut history)?;
    let ids = [failure.id, held.id, read.id, report.id];
    if ids.iter().enumerate().any(|(index, id)| {
        prior_calls.contains(*id)
            || ids[..index].contains(id)
            || task
                .iter()
                .filter(|m| m["role"] == "tool" && m["tool_call_id"] == **id)
                .count()
                != 1
    }) {
        return None;
    }
    let patch = held_patch(&held)?;
    let steps = report.result["blocked_report"]["next_steps"].as_str()?;
    let replace = patch.replace.trim();
    let quote = format!("`{replace}`");
    let authored: Value = serde_json::from_str(report.args).ok()?;
    // Native closeout trims prose and can correct unrelated measurement
    // claims. Bind the replacement in both the authored and accepted steps.
    if replace.is_empty()
        || !steps.contains(&quote)
        || !authored["next_steps"].as_str()?.contains(&quote)
        || failure.name != "apply_diff"
        || !failure.output.starts_with("ERROR: no hunks applied (")
        || serde_json::from_str::<Value>(failure.args).ok()?["path"] != patch.path
        || read.name != "read_file"
        || !patch.eligible(crate::task_origin::root_user_text(task))
    {
        return None;
    }
    let focus = super::recovery_focus::native_snapshot(read.result)?;
    let check = focus.pending_check()?;
    if !focus.observed()
        || !super::recovery_focus::native_snapshot(failure.result)?.check_matches(check)
        || focus
            .restored_edit_diagnosis(task, Some(workspace), Some(check))?
            .0
            != crate::tui::agent::RecoveryStage::Fix
    {
        return None;
    }
    let root = Path::new(workspace).canonicalize().ok()?;
    if Path::new(crate::execution_evidence::exec_cwd(held.output)?)
        .canonicalize()
        .ok()?
        != root
    {
        return None;
    }
    let source = bounded_workspace_text(&root, &patch.path, FILE_LIMIT)?;
    let (first, last) = patch.anchor_lines(&source)?;
    let args = patch.read_args(first, last);
    let governor = held
        .output
        .strip_suffix(&format!("\n\ntool:\npatch_file\narguments:\n{}", held.args))?;
    (governor.ends_with(&read_hint(&args))
        && serde_json::from_str::<Value>(read.args).ok()? == args
        && confirmed(&read, &patch, &source, first, last))
    .then_some((patch, read))
}

/// An accepted report can separate a confirmed read from the first proposal
/// on the next allowance. Revalidate the exact held patch and current file.
/// The caller still validates the evidence envelope and runs the normal gates.
pub(in crate::tui::agent) fn resumed_patch_read<'a>(
    messages: &'a [Value],
    workspace: &str,
    call: &crate::streaming::ToolCallData,
) -> Option<&'a Value> {
    let task = crate::task_origin::current_task_messages(messages);
    let allowance = task.iter().rposition(|m| m["role"] == "user")?;
    let restart = &task[allowance];
    if restart["origin"] != "runtime"
        || restart["content"].as_str()?.lines().next()
            != Some(crate::task_origin::ITERATION_ALLOWANCE)
        || task[allowance + 1..].iter().any(|m| m["role"] != "system")
        || call.name != "patch_file"
        || call.arguments.len() > 4608
        || call.id.is_empty()
    {
        return None;
    }
    let before = &task[..allowance];
    if before
        .iter()
        .any(|m| m["role"] == "tool" && m["tool_call_id"] == call.id)
        || super::super::evidence_packet::project(before, None).has_approval_barrier()
    {
        return None;
    }
    let submitted: Patch = serde_json::from_str(&call.arguments).ok()?;
    let (held, read) = confirmed_blocked_patch(before, workspace, &Default::default())?;
    (submitted == held).then_some(read.result)
}

pub(in crate::tui::agent) fn project(messages: &[Value], workspace: &str) -> Option<NextAction> {
    let h = history(messages)?;
    let root = Path::new(workspace).canonicalize().ok()?;
    if Path::new(crate::execution_evidence::exec_cwd(h.proposal.output)?)
        .canonicalize()
        .ok()?
        != root
    {
        return None;
    }
    let source = bounded_workspace_text(&root, &h.patch.path, FILE_LIMIT)?;
    let (first, last) = h.patch.anchor_lines(&source)?;
    let read = h.read.filter(|r| {
        r.id != h.failure.id
            && r.id != h.proposal.id
            && super::recovery_focus::native_snapshot(r.result)
                .is_some_and(|focus| focus.check_matches(&h.check) && !focus.requires_read())
            && confirmed(r, &h.patch, &source, first, last)
    });
    let (suggested_tool, suggested_args, instruction) = if read.is_some() {
        ("patch_file", json!(h.patch), "The diagnostic read covers your earlier proposal and its exact search still occurs once. Reconsider it against the objective. If appropriate, submit it as a new ordinary tool call, then verify the change.")
    } else {
        ("read_file", h.patch.read_args(first,last), "Your earlier patch was held for diagnosis. Inspect this current source window. If it explains the failure, reconsider the proposal after the read.")
    };
    Some(NextAction {
        proposal_call_id: h.proposal.id.into(),
        failed_check: h.check,
        confirming_read_call_id: read.map(|r| r.id.to_owned()),
        suggested_tool,
        suggested_args,
        instruction,
    })
}

/// A resumed generic Diagnose can outlive its completed read. Admit only the
/// same newly submitted patch, independently of the model's interpretation.
pub(in crate::tui::agent) fn matches_retry(
    messages: &[Value],
    call: &crate::streaming::ToolCallData,
    root: Option<&str>,
    focus: &super::recovery_focus::RecoveryFocus,
    edits: &crate::tui::agent::EditFailureMemory,
) -> bool {
    if call.name != "patch_file" || focus.requires_read() || edits.count() != 0 {
        return false;
    }
    let Some((assistant, before)) = messages.split_last() else {
        return false;
    };
    let Some([current]) = assistant["tool_calls"].as_array().map(Vec::as_slice) else {
        return false;
    };
    if assistant["role"] != "assistant"
        || current["id"] != call.id
        || current["function"]["name"] != call.name
    {
        return false;
    }
    let Some(offer) = root.and_then(|root| project(before, root)) else {
        return false;
    };
    offer
        .confirming_read_call_id
        .as_deref()
        .is_some_and(|id| id != call.id)
        && offer.proposal_call_id != call.id
        && focus.check_matches(&offer.failed_check)
        && serde_json::from_str::<Value>(&call.arguments).ok().as_ref()
            == Some(&offer.suggested_args)
}

#[cfg(test)]
#[path = "diagnosis_tests.rs"]
mod tests;
