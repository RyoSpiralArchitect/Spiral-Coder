//! A request-only account of what each role contributed to the current task.
//! Only native offers, explicit replies and correlated tool receipts supply facts.
use super::super::{failure_diagnostics, iteration_handoff, recovery_focus, requirement_proof};
use super::output_comparison::OutputComparison;
use crate::execution_evidence::{exec_cwd, exec_outcome, file_edit_succeeded};
use crate::streaming::ToolCallData;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(crate) mod failed_revision;
pub(crate) mod fixture_measurement;
pub(crate) mod input_probe;
pub(crate) mod reread;
mod source_branch;
pub(crate) mod unchanged;

struct Receipt<'a> {
    call: ToolCallData,
    row: &'a Value,
    index: usize,
}

fn complete_tool_history_after(task: &[Value], receipts: &[Receipt<'_>], index: usize) -> bool {
    let rows = task[index + 1..]
        .iter()
        .filter(|row| row["role"] == "tool")
        .count();
    rows == receipts
        .iter()
        .rev()
        .take_while(|r| r.index > index)
        .count()
}

fn receipts(task: &[Value]) -> Vec<Receipt<'_>> {
    // A short ID in this view has to identify exactly one call and result.
    let mut counts = BTreeMap::<&str, (usize, usize, usize)>::new();
    for (index, row) in task.iter().enumerate() {
        if row["role"] == "assistant" {
            for id in row["tool_calls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["id"].as_str())
            {
                counts.entry(id).or_default().0 += 1;
            }
        } else if row["role"] == "tool" {
            if let Some(id) = row["tool_call_id"].as_str() {
                let entry = counts.entry(id).or_default();
                entry.1 += 1;
                entry.2 = index;
            }
        }
    }
    recovery_focus::correlated_results(task)
        .filter_map(|(call, row)| {
            let &(1, 1, index) = counts.get(call.id.as_str())? else {
                return None;
            };
            (call.id.len() <= 200).then_some(Receipt { call, row, index })
        })
        .collect()
}

fn edit(receipt: &Receipt<'_>) -> Option<Value> {
    let Receipt { call, row, .. } = receipt;
    let result = row["content"].as_str()?;
    if !file_edit_succeeded(&call.name, result) {
        return None;
    }
    let args: Value = serde_json::from_str(&call.arguments).ok()?;
    let path = args["path"]
        .as_str()
        .filter(|p| !p.is_empty() && p.len() <= 512)?;
    let header = result.trim_start().lines().next()?;
    let target = match call.name.as_str() {
        "write_file" => header.strip_prefix("OK: wrote '")?,
        "patch_file" => header.strip_prefix("OK: patched '")?,
        "apply_diff" => {
            let (counts, target) = header
                .strip_prefix("OK: applied ")?
                .split_once(" hunk(s) to '")?;
            if counts.split_once('/')?.0.parse::<usize>().ok()? == 0 {
                return None;
            }
            target
        }
        _ => return None,
    };
    let suffix = target.strip_prefix(path)?.strip_prefix('\'')?;
    if !suffix.is_empty() && !suffix.starts_with(" (") {
        return None;
    }
    Some(json!({"path":path, "tool":call.name, "call_id":call.id}))
}

fn assertion_at_failure<'a>(
    output: &str,
    path: &str,
    cwd: &str,
    body: &'a str,
) -> Option<(&'a str, Option<usize>)> {
    let file = std::path::Path::new(cwd).join(path);
    let absolute = format!("File \"{}\", line ", file.to_str()?);
    let relative = format!("File \"{path}\", line ");
    let mut sites = failure_diagnostics::retained_digest_lines(output)?
        .into_iter()
        .filter_map(|line| {
            let line = line.trim();
            let (n, _) = line
                .strip_prefix(&absolute)
                .or_else(|| line.strip_prefix(&relative))?
                .split_once(',')?;
            let line_number = n.parse::<usize>().ok()?;
            let source = body.lines().nth(line_number.checked_sub(1)?)?.trim();
            (source.contains("assertEqual(") && source.len() <= 320)
                .then_some((source, line_number))
        });
    let (assertion, first_line) = sites.next()?;
    let mut unique_line = Some(first_line);
    for (other, line) in sites {
        if other != assertion {
            return None;
        }
        if line != first_line {
            unique_line = None;
        }
    }
    Some((assertion, unique_line))
}

struct Comparison {
    observation: Value,
    current: Option<OutputComparison>,
    assertion_site: Option<(String, usize)>,
}

fn comparison(task: &[Value], results: &[Receipt<'_>], root: Option<&str>) -> Option<Comparison> {
    // Never revive an older comparison when the latest captured one cannot be attributed.
    let latest = task.iter().rposition(|row| {
        row["role"] == "tool" && row.pointer("/recovery_focus/comparison").is_some()
    })?;
    let (index, receipt) = results
        .iter()
        .enumerate()
        .find(|(_, r)| r.index == latest)?;
    let Receipt { call, row, .. } = receipt;
    let frame = row
        .pointer("/recovery_focus/comparison/frame")?
        .as_str()
        .filter(|s| s.len() <= 2048)?;
    let cwd = row["content"].as_str().and_then(exec_cwd)?;
    if root.is_some_and(|root| std::path::Path::new(root) != std::path::Path::new(cwd)) {
        return None;
    }
    let focus = recovery_focus::native_snapshot(row)?;
    let source = focus.comparison_source(task, call, row, Some(cwd))?;
    let earlier = &results[..index];
    let original = earlier
        .iter()
        .find(|r| r.call.id == source.latest_failure_call_id)?;
    // A new read cannot remeasure operands captured before an unaccounted edit.
    if !complete_tool_history_after(task, results, original.index) {
        return None;
    }
    let read = earlier
        .iter()
        .find(|r| r.call.id == source.diagnostic_read_call_id)?;
    let later = &results[index + 1..];
    // A passing native run of the original check retires the old difference.
    if later.iter().any(|r| {
        let c = &r.call;
        let text = r.row["content"].as_str().unwrap_or_default();
        c.name == "exec"
            && exec_cwd(text) == Some(cwd)
            && exec_outcome(text) == Some(true)
            && super::super::parse_exec_command_from_args(&c.arguments).as_deref()
                == Some(source.failed_check.as_str())
    }) {
        return None;
    }
    let mut observation = json!({"comparison_call_id":call.id, "failure_call_id":original.call.id,
            "read_call_id":read.call.id, "check":source.failed_check, "frame":frame,
            "later_recorded_edit":later.iter().any(|r| edit(r).is_some())});
    // A different source revision could put a different assertion on the same line.
    let source_changed = earlier
        .iter()
        .filter(|r| r.index > original.index)
        .any(|r| {
            if r.call.name == "exec" {
                return r.row["content"]
                    .as_str()
                    .is_some_and(crate::execution_evidence::exec_may_have_run)
                    && super::super::parse_exec_command_from_args(&r.call.arguments).is_none_or(
                        |cmd| {
                            super::super::exec_may_mutate_for_evaluation(
                                &cmd,
                                Some(&source.failed_check),
                            )
                        },
                    );
            }
            edit(r)
                .and_then(|e| crate::task_scope::relative_path(e["path"].as_str()?, Some(cwd)))
                .as_deref()
                == Some(source.failure_path.as_str())
        });
    let mut current = None;
    let mut assertion_site = None;
    if let Some((assertion, line)) = read.row["content"]
        .as_str()
        .filter(|_| read.index > original.index && !source_changed)
        .and_then(|out| crate::file_tools::read_range::fresh_full_body(&source.failure_path, out))
        .and_then(|body| {
            assertion_at_failure(
                original.row["content"].as_str()?,
                &source.failure_path,
                cwd,
                body,
            )
        })
    {
        assertion_site = line.map(|n| (source.failure_path.clone(), n));
        observation["assertion_from_source"] = json!(assertion);
        if let Some(binding) = super::operand_binding::bind(assertion, frame) {
            observation.as_object_mut()?.remove("frame");
            // An earlier capture remains history after an edit or another run
            // of the check. Only a fresh one can support an edit prediction.
            let superseded = later.iter().any(|r| {
                let output = r.row["content"].as_str().unwrap_or_default();
                file_edit_succeeded(&r.call.name, output)
                    || (r.call.name == "exec"
                        && crate::execution_evidence::exec_may_have_run(output)
                        && super::super::parse_exec_command_from_args(&r.call.arguments)
                            .is_none_or(|cmd| {
                                (cmd == source.failed_check && exec_cwd(output) == Some(cwd))
                                    || super::super::exec_may_mutate_for_evaluation(
                                        &cmd,
                                        Some(&source.failed_check),
                                    )
                            }))
            });
            if !superseded {
                current = OutputComparison::from_binding(&call.id, &binding);
            }
            observation["source_bound_operands"] = binding;
        }
    }
    Some(Comparison {
        observation,
        current,
        assertion_site,
    })
}

fn task_comparison(messages: &[Value], root: Option<&str>) -> Option<Comparison> {
    let task = crate::task_origin::current_task_messages(messages);
    if !task
        .first()
        .is_some_and(crate::task_origin::is_human_request)
        || !task
            .iter()
            .any(|r| r.pointer("/recovery_focus/comparison").is_some())
    {
        return None;
    }
    comparison(task, &receipts(task), root)
}

pub(crate) fn current_output(messages: &[Value], root: Option<&str>) -> Option<OutputComparison> {
    task_comparison(messages, root)?.current
}

/// A superseded capture may label what an earlier run printed, never what the
/// current checkout prints. A passing original check retires both views.
pub(crate) fn measured_read_output(
    messages: &[Value],
    root: Option<&str>,
) -> Option<(OutputComparison, bool)> {
    let comparison = task_comparison(messages, root)?;
    if let Some(current) = comparison.current {
        return Some((current, true));
    }
    let observation = comparison.observation;
    let old = OutputComparison::from_binding(
        observation["comparison_call_id"].as_str()?,
        &observation["source_bound_operands"],
    )?;
    Some((old, false))
}

/// Independently resolve the same native observation at forwarding time.
pub(crate) fn edit_comparison(
    messages: &[Value],
    root: Option<&str>,
    path: &str,
) -> Option<(OutputComparison, bool)> {
    let comparison = task_comparison(messages, root)?;
    let declared_source = comparison.declares_source(messages, path);
    Some((comparison.current?, declared_source))
}

impl Comparison {
    fn declares_source(&self, messages: &[Value], path: &str) -> bool {
        requirement_proof::parse(crate::task_origin::root_user_text(messages))
            .ok()
            .flatten()
            .is_some_and(|contract| {
                contract.has_source_for_baseline(
                    path,
                    self.observation["check"].as_str().unwrap_or_default(),
                )
            })
    }
}

fn review_exchange(task: &[Value], results: &[Receipt<'_>]) -> Option<Value> {
    let (mark, reply, decision, offer) = requirement_proof::AuthoredTests::review_response(task)?;
    let (path, original, reason) = offer.attribution();
    let source = results
        .iter()
        .find(|r| r.index < mark && r.call.id == original)?;
    if edit(source)?["path"] != path {
        return None;
    }
    let mut review = json!({"path":path,"reviewed_edit_call_id":original,
        "observer_proposal_excerpt":super::super::truncate_output(reason,400),
        "coder_reply":decision.label()});
    if let Some(action) = results
        .iter()
        .filter(|r| r.index > reply)
        .filter_map(edit)
        .find(|e| e["path"] == path)
    {
        review["later_coder_edit_call_id"] = action["call_id"].clone();
    }
    Some(review)
}

fn coder_report(task: &[Value], results: &[Receipt<'_>]) -> Option<Value> {
    let receipt = results.iter().rev().find(|r| r.call.name == "done")?;
    if !super::super::blocked_report::is_accepted_closeout(task, receipt.index.checked_sub(1)?) {
        return None;
    }
    let args: Value = serde_json::from_str(&receipt.call.arguments).ok()?;
    let quote = args["summary"].as_str()?.trim();
    let observation = super::super::report_observation::ReportObservation::from_messages(
        &task[..receipt.index - 1],
        None,
    );
    let prose = observation
        .as_ref()
        .map_or_else(|| quote.to_owned(), |o| o.prose(quote));
    let saved = receipt.row["blocked_report"]["summary"].as_str()?;
    // Old reports stored the authored prose verbatim. Check both representations
    // against the native call before carrying either across a role boundary.
    if quote.is_empty() || (saved != quote && saved != prose) {
        return None;
    }
    Some(
        json!({"author":"Coder","outcome":"blocked","call_id":receipt.call.id,
        "summary_excerpt":super::super::truncate_output(&prose,400)}),
    )
}

pub(super) fn facts(messages: &[Value], root: Option<&str>) -> Option<Value> {
    let task = crate::task_origin::current_task_messages(messages);
    if !task
        .first()
        .is_some_and(crate::task_origin::is_human_request)
    {
        return None;
    }
    let results = receipts(task);
    let mut facts = serde_json::Map::new();
    if let Some(last) = results.iter().rev().find_map(edit) {
        facts.insert("coder_edit".into(), last);
    }
    if let Some(report) = coder_report(task, &results) {
        facts.insert("coder_report".into(), report);
    }
    if let Some(note) = iteration_handoff::Note::from_task(task) {
        let (source, proposal) = note.author_and_proposal();
        facts.insert("observer_handoff".into(), json!({"author":"Observer","source_task_id":source, "proposal_excerpt":super::super::truncate_output(proposal,400)}));
    }
    if let Some(review) = review_exchange(task, &results) {
        facts.insert("review_exchange".into(), review);
    }
    if let Some(measurement) = fixture_measurement::latest(task, &results, root) {
        facts.insert("fixture_measurement".into(), measurement);
    }
    if let Some(mut frame) = comparison(task, &results, root) {
        if let Some(branch) = source_branch::project(
            task,
            &results,
            root,
            &frame,
            facts.get("fixture_measurement"),
        ) {
            facts.insert("source_branch".into(), branch);
        }
        if let Some(probe) = unchanged::project(task, &results, &frame) {
            frame.observation["unchanged_after_edit"] = json!(probe);
        }
        if let Some(changes) = frame.current {
            frame.observation["output_comparison"] = json!(changes);
        }
        facts.insert("tool_observation".into(), frame.observation);
    }
    (!facts.is_empty()).then_some(Value::Object(facts))
}

pub(super) fn view(role: &str, facts: &Value) -> Value {
    let perspective = if role == "Coder" {
        "I am continuing the Coder role. I made the recorded Coder edits, replies and reports. The Observer supplied the proposals."
    } else {
        "I am continuing the Observer role. I supplied the recorded Observer proposals. The Coder made the edits, replies and reports."
    };
    let mut history = json!({"perspective":perspective,"use":"Runtime-assembled role history. First person identifies a task role across calls. Compare prior claims with the tool observation and its source before choosing the next action. Agreement between roles can repeat an error. An edit records a change. Verify its correctness with a check. When reporting numbers, stdout is the observed operand and the other assertion operand supplies the expected value. If the comparison predates a change, report it as historical and give the latest check outcome separately.","receipts":facts});
    if facts.get("source_branch").is_some() {
        history["branch_guidance"] = json!(source_branch::GUIDANCE);
    }
    if role == "Coder"
        && facts
            .pointer("/tool_observation/unchanged_after_edit")
            .is_some()
    {
        history["input_probe"] = json!(unchanged::PROBE);
    }
    history
}

pub(crate) fn attach_observer(packet: &mut Value, messages: &[Value]) {
    let Some(fields) = packet.as_object_mut() else {
        return;
    };
    fields.remove("role_history");
    let task = crate::task_origin::current_task_messages(messages);
    if task.len() <= super::history::RECENT_MESSAGES
        && !task.iter().any(|r| {
            r.get("iteration_handoff").is_some()
                || r.get("blocked_report").is_some()
                || r.pointer("/recovery_focus/test_review_offer").is_some()
                || r.pointer("/recovery_focus/comparison").is_some()
        })
    {
        return;
    }
    if let Some(facts) = facts(task, fields.get("tool_root").and_then(Value::as_str)) {
        fields.insert("role_history".into(), view("Observer", &facts));
    }
}

pub(crate) fn observer_prefix(packet: &Value) -> String {
    let Some(history) = packet.get("role_history") else {
        return String::new();
    };
    let mut prefix = format!("[Task role history]\n{}\n", super::render(history));
    if history
        .pointer("/receipts/tool_observation/output_comparison")
        .is_some()
    {
        prefix.push_str("Use output_comparison as the measurement for this input: observed is what stdout returned, target is what the assertion expects. For a read, identify the unresolved branch or value the read will distinguish. For a source edit addressing a named field, trace the failing input through the proposed change. Distinguish stored input values from returned output. Include output_effect with comparison_call_id, field, observed and predicted JSON values (integer or null). If the output would stay the same or the branch is unknown, choose a discriminating observation. The original check measures the result after the edit.\n");
    }
    if history
        .pointer("/receipts/tool_observation/unchanged_after_edit")
        .is_some()
    {
        prefix.push_str(unchanged::PROBE);
        prefix.push('\n');
    }
    prefix
}
