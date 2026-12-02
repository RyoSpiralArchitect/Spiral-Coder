//! Recall the failure seen on a specific file revision when the Coder considers undoing an edit.
use super::{comparison, edit, fixture_measurement, receipts, Receipt};
use crate::execution_evidence::{exec_cwd, exec_may_have_run, exec_outcome, file_edit_succeeded};
use crate::tui::agent::{
    exec_may_mutate_for_evaluation, failure_diagnostics, parse_exec_command_from_args,
    read_context::reconstruct_edit, recovery_focus::DiagnosticFollowup, requirement_proof,
    verification::hash_text,
};
use ring::digest::{digest, SHA256};
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;

const MAX_RESULTS: usize = 96;
const MAX_BYTES: usize = 32 * 1024;

#[derive(Debug, Serialize)]
pub(crate) struct FailedRevision {
    path: String,
    check: String,
    #[serde(flatten)]
    previous: Tested,
    #[serde(skip_serializing_if = "Option::is_none")]
    restored_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    later_measurement: Option<Measurement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) post_edit_comparison: Option<PendingComparison>,
    #[serde(skip)]
    last_source: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PendingComparison {
    pub(crate) failure_call_id: String,
    pub(crate) check_id: String,
    #[serde(skip)]
    pub(crate) command: String,
}

#[derive(Debug, Serialize)]
struct Measurement {
    input: String,
    #[serde(flatten)]
    output: super::OutputComparison,
}

#[derive(Debug, Default, Serialize)]
struct Failure {
    #[serde(skip_serializing_if = "Option::is_none")]
    exact_failure_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failing_test: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    measurement: Option<Measurement>,
}

#[derive(Debug, Serialize)]
struct Tested {
    source_call_id: String,
    source_sha256: String,
    changed_by: String,
    prior_line: usize,
    prior_excerpt: String,
    failure: Failure,
    #[serde(skip)]
    body: String,
}

struct Source {
    id: String,
    body: String,
    rendered_hash: Option<u64>,
}

#[derive(Default)]
struct Timeline {
    source: Option<Source>,
    failure: Failure,
    previous: VecDeque<Tested>,
    last_edit: Option<String>,
}

impl Timeline {
    fn read(&mut self, id: &str, body: &str, rendered: &str) {
        if self.source.as_ref().is_some_and(|s| s.body != body) {
            *self = Self::default();
        }
        self.source = Some(Source {
            id: id.to_owned(),
            body: body.to_owned(),
            rendered_hash: Some(hash_text(rendered)),
        });
    }

    fn change(&mut self, receipt: &Receipt<'_>, path: &str, args: &Value, output: &str) {
        let Some(old) = self.source.take() else {
            *self = Self::default();
            return;
        };
        let Some(after) = reconstruct_edit(
            &receipt.call.name,
            path,
            args,
            &old.body,
            old.rendered_hash,
            output,
        )
        .filter(|body| body.len() <= MAX_BYTES) else {
            *self = Self::default();
            return;
        };
        let id = &receipt.call.id;
        let failure = std::mem::take(&mut self.failure);
        if failure.exact_failure_call_id.is_some() || failure.measurement.is_some() {
            let common = old
                .body
                .lines()
                .zip(after.lines())
                .take_while(|(a, b)| a == b)
                .count();
            let excerpt = old.body.lines().nth(common).unwrap_or("");
            let fingerprint = digest(&SHA256, old.body.as_bytes());
            self.previous.push_back(Tested {
                source_call_id: old.id,
                source_sha256: fingerprint
                    .as_ref()
                    .iter()
                    .map(|n| format!("{n:02x}"))
                    .collect(),
                changed_by: id.clone(),
                prior_line: common + 1,
                prior_excerpt: excerpt.trim().chars().take(180).collect(),
                failure,
                body: old.body,
            });
            if self.previous.len() > 4 {
                self.previous.pop_front();
            }
        }
        self.source = Some(Source {
            id: id.clone(),
            body: after,
            rendered_hash: None,
        });
        self.last_edit = Some(id.clone());
    }
}

fn measured(
    task: &[Value],
    results: &[Receipt<'_>],
    root: &str,
    check: &str,
) -> Option<Measurement> {
    let r = results.last()?;
    let frame = comparison(&task[..=r.index], results, Some(root))?;
    if frame.observation["check"] != check {
        return None;
    }
    let input = frame.observation["source_bound_operands"]["capture"]
        .as_str()?
        .lines()
        .find_map(|line| line.strip_prefix("Assertion input label: "))?;
    if !crate::fixture_input_probe::Args::valid_label(input) {
        return None;
    }
    Some(Measurement {
        input: input.into(),
        output: frame.current?,
    })
}

pub(crate) fn project(
    messages: &[Value],
    root: Option<&str>,
    check: Option<&str>,
    followup: Option<&DiagnosticFollowup>,
) -> Option<FailedRevision> {
    let (root, check) = (root?, check?);
    let task = crate::task_origin::current_task_messages(messages);
    let contract = requirement_proof::parse(crate::task_origin::root_user_text(task)).ok()?;
    let results = receipts(task);
    let start = results.len().saturating_sub(MAX_RESULTS);
    let scope = |p: &str| crate::task_scope::relative_path(p, Some(root));
    let mut edited = results[start..]
        .iter()
        .rev()
        .filter_map(edit)
        .filter_map(|e| scope(e["path"].as_str()?));
    let path = match contract {
        Some(contract) => edited.find(|p| contract.has_source_for_baseline(p, check))?,
        None => {
            let only = edited.next()?;
            edited.all(|p| p == only).then_some(only)?
        }
    };
    let mut state = Timeline::default();
    let mut next_row = results.get(start)?.index;
    for (i, r) in results.iter().enumerate().skip(start) {
        // Orphan or ambiguous tool output can conceal a change to the file.
        if task[next_row..r.index].iter().any(|m| m["role"] == "tool") {
            state = Timeline::default();
        }
        next_row = r.index + 1;
        let output = r.row["content"].as_str()?;
        if r.call.name == "exec" {
            if !exec_may_have_run(output) {
                continue;
            }
            let cmd = parse_exec_command_from_args(&r.call.arguments)?;
            if exec_cwd(output) != Some(root) {
                state = Timeline::default();
            } else if cmd == check {
                match exec_outcome(output) {
                    Some(false) if state.source.is_some() => {
                        // A rerun can fail on a different input at the same assertion.
                        state.failure.measurement = None;
                        state.failure.exact_failure_call_id = Some(r.call.id.clone());
                        state.failure.failing_test =
                            failure_diagnostics::retained_digest_lines(output)
                                .into_iter()
                                .flatten()
                                .find(|l| l.starts_with("FAIL: ") || l.starts_with("ERROR: "))
                                .map(|l| l.chars().take(200).collect());
                    }
                    _ => state = Timeline::default(),
                }
            } else if r.row.pointer("/recovery_focus/comparison").is_some() {
                if let Some(m) =
                    measured(task, &results[..=i], root, check).filter(|_| state.source.is_some())
                {
                    state.failure.measurement = Some(m);
                } else {
                    state = Timeline::default();
                }
            } else if exec_may_mutate_for_evaluation(&cmd, Some(check))
                && !(r.call.arguments.contains(" probe-fixture-input ")
                    && fixture_measurement::latest(&task[..=r.index], &results[..=i], Some(root))
                        .is_some())
            {
                state = Timeline::default();
            }
            continue;
        }
        let changed = file_edit_succeeded(&r.call.name, output);
        if r.call.name != "read_file" && !changed {
            continue;
        }
        let args: Value = serde_json::from_str(&r.call.arguments).ok()?;
        let raw_path = args["path"].as_str()?;
        if scope(raw_path).as_deref() != Some(path.as_str()) {
            continue;
        }
        if changed {
            if edit(r).is_some() && r.call.arguments.len() <= 3 * MAX_BYTES {
                state.change(r, raw_path, &args, output);
            } else {
                state = Timeline::default();
            }
        } else if let Some(body) = crate::file_tools::read_range::fresh_full_body(raw_path, output)
            .filter(|s| s.len() <= MAX_BYTES)
        {
            state.read(&r.call.id, body, output);
        }
    }
    if task[next_row..].iter().any(|m| m["role"] == "tool") {
        return None;
    }
    let current = state.source?;
    let last_edit = state.last_edit?;
    let restored = state.previous.iter().rposition(|s| s.body == current.body);
    let previous = match restored {
        Some(i) => state.previous.remove(i)?,
        None => state
            .previous
            .pop_back()
            .filter(|s| s.changed_by == last_edit)?,
    };
    let later_measurement = state.failure.measurement;
    let post_edit_comparison = followup
        .filter(|f| {
            restored.is_none()
                && later_measurement.is_none()
                && state.failure.exact_failure_call_id.as_ref() == Some(&f.latest_failure_call_id)
        })
        .and_then(|f| {
            let check = f.comparison_check()?;
            Some(PendingComparison {
                failure_call_id: f.latest_failure_call_id.clone(),
                check_id: check.id,
                command: check.command,
            })
        });
    Some(FailedRevision {
        path,
        check: check.into(),
        previous,
        restored_by: restored.map(|_| last_edit),
        later_measurement,
        post_edit_comparison,
        last_source: current.body,
    })
}

impl FailedRevision {
    pub(crate) fn covers_read(&self, args: &Value, root: Option<&str>) -> bool {
        let Some(root) = root else { return false };
        let Ok(read) =
            serde_json::from_value::<crate::file_tools::read_range::ReadRequest>(args.clone())
        else {
            return false;
        };
        let first = read.start_line.unwrap_or(1);
        crate::task_scope::relative_path(&read.path, Some(root)).as_deref()
            == Some(self.path.as_str())
            && first > 0
            && first <= self.last_source.lines().count()
            && read.end_line.is_none_or(|last| last >= first)
            && crate::file_tools::read_range::bounded_workspace_text(
                std::path::Path::new(root),
                &self.path,
                self.last_source.len() as u64,
            )
            .as_deref()
                == Some(self.last_source.as_str())
    }

    pub(crate) const GUIDANCE: &str = "The prior_failed_revision records a file version and its failure. A new failure at the same assertion can concern a different input. When post_edit_comparison is present, use its check_id if offered or the command and cwd in diagnostic_followup.unittest_comparison.arguments. Measure the current input and operands before undoing the edit. Compare the two labelled observations and trace the relevant branch. A deliberate rollback is available. Use the original check to measure the repair.";

    pub(crate) fn handoff(&self, tool: &str, args: &Value, root: Option<&str>) -> Option<String> {
        let editing = matches!(tool, "patch_file" | "write_file" | "apply_diff");
        let situation = if editing {
            let path = args["path"].as_str()?;
            if crate::task_scope::relative_path(path, root).as_deref() != Some(self.path.as_str()) {
                return None;
            }
            let candidate = match tool {
                "patch_file" => {
                    crate::file_tools::json_patch::prepare(path, &self.last_source, args).ok()?
                }
                "apply_diff" => {
                    crate::file_tools::edit_preview::diff(
                        path,
                        &self.last_source,
                        args["diff"].as_str()?,
                    )
                    .ok()?
                    .0
                }
                _ => args["content"].as_str()?.to_owned(),
            };
            if candidate != self.previous.body || candidate == self.last_source {
                return None;
            }
            "This proposed edit restores the previously tested file contents on the recorded source."
        } else if matches!(
            tool,
            "read_file" | "exec" | "search_files" | "glob" | "list_dir"
        ) {
            if self.restored_by.is_some() {
                "The last recorded source edit restored the previously tested file contents."
            } else {
                "Consider the prior failure before undoing the recorded source edit."
            }
        } else {
            return None;
        };
        let p = &self.previous;
        let mut text = format!(
            "{situation} {} line {} previously contained {}. The original check is {}.",
            self.path,
            p.prior_line,
            serde_json::to_string(&p.prior_excerpt).ok()?,
            self.check
        );
        if let Some(id) = &p.failure.exact_failure_call_id {
            text.push_str(&format!(" Exact check {id} failed."));
        }
        if let Some(m) = &p.failure.measurement {
            text.push_str(&format!(
                " On that version, {} for {} measured {}.",
                m.output.call_id,
                m.input,
                m.output.field_values()
            ));
        }
        if let Some(m) = &self.later_measurement {
            text.push_str(&format!(
                " A separate later comparison {} for {} measured {}.",
                m.output.call_id,
                m.input,
                m.output.field_values()
            ));
            if let Some(earlier) = &p.failure.measurement {
                if earlier.input != m.input {
                    text.push_str(" The captures name different inputs. Trace the branch for the later input before undoing the edit.");
                } else if earlier.output.fields == m.output.fields {
                    text.push_str(" The same labelled input still has the same measured difference. Use the retained fixture evidence to distinguish another source for that output.");
                }
            }
        }
        text.push_str(
            " Identify a changed condition justifying a rollback or test a different branch.",
        );
        Some(text)
    }
}
