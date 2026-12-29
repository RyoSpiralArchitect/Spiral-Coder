//! Native evidence for an assertion comparison or a different diagnostic step.
use super::*;
use crate::execution_evidence::{exec_cwd, exec_may_have_run, exec_outcome, file_edit_succeeded};
use crate::file_tools::read_range;

#[path = "diagnostic_followup/caller.rs"]
mod caller;
#[path = "diagnostic_followup/process_rejection.rs"]
mod process_rejection;
#[path = "diagnostic_followup/reported_subtests.rs"]
mod reported_subtests;
#[path = "diagnostic_followup/unittest_comparison.rs"]
mod unittest_comparison;

#[path = "diagnostic_followup/source_prefix.rs"]
mod source_prefix;
#[path = "diagnostic_followup/source_repair.rs"]
mod source_repair;
use source_prefix::{PrefixExcerpt, SourcePrefix};
use source_repair::{adds_source_lines, SourceRead, SourceRepair, SourceWindow};

const MAX_COMPARABLE_BYTES: usize = 16 * 1024;

#[derive(Debug, Serialize)]
pub(crate) struct DiagnosticFollowup {
    pub(in crate::tui::agent) failed_check: String,
    pub(in crate::tui::agent) failure_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    earlier_failure_call_id: Option<String>,
    pub(in crate::tui::agent) latest_failure_call_id: String,
    pub(in crate::tui::agent) diagnostic_read_call_id: String,
    matching_failures: usize,
    diagnostic: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    unittest_comparison: Option<unittest_comparison::UnittestComparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comparison_check_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reported_subtests: Option<reported_subtests::ReportedSubtests>,
    #[serde(skip_serializing_if = "Option::is_none")]
    process_rejection: Option<process_rejection::ProcessRejection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unchanged_after_patch: Option<reported_subtests::UnchangedAfterPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_repair: Option<SourceRepair>,
    #[serde(skip)]
    first_read_just_returned: bool,
    #[serde(skip)]
    source_read_just_returned: bool,
}

#[derive(Debug, Serialize)]
pub(in crate::tui::agent) struct ComparisonReceipt<'a> {
    frame: &'a str,
}

impl ComparisonReceipt<'_> {
    pub(in crate::tui::agent) fn attach(&self, mut message: Value) -> Value {
        message[METADATA_KEY]["comparison"] = json!(self);
        message
    }
}

impl DiagnosticFollowup {
    pub(in crate::tui::agent) fn has_reported_subtests(&self) -> bool {
        self.reported_subtests.is_some()
    }

    pub(in crate::tui::agent) fn include_caller(&mut self, messages: &[Value], root: &Path) {
        if let Some(edit) = &mut self.unchanged_after_patch {
            edit.include_caller(messages, root);
        }
    }

    pub(in crate::tui::agent) fn caller_location(&self) -> Option<Value> {
        let patch = self.unchanged_after_patch.as_ref()?;
        Some(
            json!({"patch_call_id":patch.patch_call_id,"path":patch.path,"caller":patch.caller.as_ref()?}),
        )
    }

    pub(in crate::tui::agent) fn has_unchanged_after_patch(&self) -> bool {
        self.unchanged_after_patch.is_some()
    }

    pub(in crate::tui::agent) fn has_unittest_comparison(&self) -> bool {
        self.unittest_comparison.is_some()
    }

    pub(in crate::tui::agent) fn matches_unittest_comparison(&self, args: &Value) -> bool {
        let Some(comparison) = &self.unittest_comparison else {
            return false;
        };
        if let Some(id) = args.get("check_id") {
            return self
                .comparison_check_id
                .as_deref()
                .is_some_and(|current| id == current)
                && comparison.matches_selection(args);
        }
        comparison.matches_arguments(args)
    }

    pub(in crate::tui::agent) fn comparison_check(
        &self,
    ) -> Option<crate::tui::agent::check_catalog::Check> {
        Some(crate::tui::agent::check_catalog::Check {
            id: self.comparison_check_id.clone()?,
            command: self.unittest_comparison.as_ref()?.command().to_owned(),
        })
    }

    pub(in crate::tui::agent) fn include_comparison_check_cost(
        &mut self,
        required: &[String],
        pending: &[String],
        test_cmd: Option<&str>,
    ) {
        if let Some(comparison) = self.unittest_comparison.as_mut() {
            if crate::tui::agent::task_harness::benchmark_proof::exec_invalidates_proof(
                comparison.command(),
                required,
                test_cmd,
            ) {
                comparison.checks_to_refresh = required
                    .iter()
                    .filter(|check| !pending.contains(check))
                    .cloned()
                    .collect();
            }
        }
    }

    pub(in crate::tui::agent) fn observed_comparison<'a>(
        &self,
        command: &str,
        cwd: &str,
        output: &'a str,
    ) -> Option<ComparisonReceipt<'a>> {
        let frame = self
            .unittest_comparison
            .as_ref()?
            .observed_frame(command, cwd, output)?;
        Some(ComparisonReceipt { frame })
    }

    pub(in crate::tui::agent) fn has_source_repair(&self) -> bool {
        self.source_repair.is_some()
    }

    pub(in crate::tui::agent) fn accepts_source_range(
        &self,
        read: &read_range::ReadRequest,
        root: &str,
    ) -> bool {
        self.source_repair
            .as_ref()
            .is_some_and(|source| source.accepts_range(read, root))
    }

    pub(crate) fn covered_source_read(&self, args: &Value, root: &str) -> Option<String> {
        self.source_repair
            .as_ref()?
            .covered_read(&serde_json::from_value(args.clone()).ok()?, root)
    }

    pub(crate) fn observed_source_fragment(&self, path: &str, fragment: &str) -> bool {
        self.source_repair
            .as_ref()
            .is_some_and(|source| source.contains_fragment(path, fragment))
    }

    pub(crate) fn observed_source_identifier(&self, path: &str, identifier: &str) -> bool {
        self.source_repair
            .as_ref()
            .is_some_and(|source| source.contains_identifier(path, identifier))
    }

    pub(in crate::tui::agent) fn is_additional_source_return(&self) -> bool {
        self.source_read_just_returned
            && self
                .source_repair
                .as_ref()
                .is_some_and(|source| source.previous_read_call_id.is_some())
    }

    pub(in crate::tui::agent) fn should_yield(&self) -> bool {
        let first_actionable_failure = if self.has_unittest_comparison()
            || self.has_reported_subtests()
            || self.process_rejection.is_some()
        {
            1
        } else {
            2
        };
        self.source_read_just_returned
            || (self.matching_failures == first_actionable_failure && self.first_read_just_returned)
    }
}

struct Read<'a> {
    call_id: String,
    result: &'a str,
}

struct Cycle<'a> {
    output: String,
    latest_failure: String,
    earlier_failure: Option<String>,
    matching_failures: usize,
    earlier_read_result: Option<&'a str>,
    first_read: Option<Read<'a>>,
    source_read: Option<SourceRead<'a>>,
    source_prefix: Option<SourcePrefix<'a>>,
    source_windows: Vec<SourceWindow<&'a str>>,
}

impl RecoveryFocus {
    pub(in crate::tui::agent) fn matches_current_focused_exec(
        &self,
        call: &ToolCallData,
        messages: &[Value],
        root: Option<&str>,
    ) -> bool {
        if self.observed() && call.name == "exec" && call.arguments.contains("probe-fixture-input ")
        {
            return serde_json::from_str::<Value>(&call.arguments).is_ok_and(|args| {
                root.is_some()
                    && args["cwd"].as_str() == root
                    && crate::tui::agent::context_compaction::role_memory::input_probe::project(
                        messages, root,
                    )
                    .is_some_and(|probe| {
                        args["command"].as_str() == Some(probe.check.command.as_str())
                    })
            });
        }
        if call.name != "exec" || !call.arguments.contains("Focused unittest:") {
            return false;
        }
        serde_json::from_str::<Value>(&call.arguments).is_ok_and(|arguments| {
            self.diagnostic_followup(messages, root)
                .is_some_and(|followup| followup.matches_unittest_comparison(&arguments))
        })
    }

    pub(super) fn retained_comparison(
        &self,
        messages: &[Value],
        call: &ToolCallData,
        message: &Value,
        root: Option<&str>,
    ) -> bool {
        self.comparison_source(messages, call, message, root)
            .is_some()
    }

    pub(in crate::tui::agent) fn comparison_source(
        &self,
        messages: &[Value],
        call: &ToolCallData,
        message: &Value,
        root: Option<&str>,
    ) -> Option<DiagnosticFollowup> {
        let command = super::super::parse_exec_command_from_args(&call.arguments)
            .filter(|command| command.contains("Focused unittest:"))?;
        let result = message["content"].as_str().unwrap_or_default();
        let cwd = exec_cwd(result).filter(|cwd| Some(*cwd) == root)?;
        if super::super::parse_exit_code_from_tool_text(result) != Some(1) {
            return None;
        }
        let frame = message[METADATA_KEY]["comparison"]["frame"]
            .as_str()
            .filter(|frame| result.contains(frame))?;
        // Rebuild the diagnostic as it was when this comparison ran. The
        // active focus can already be waiting for verification after an edit.
        let observed = self
            .pending
            .as_ref()
            .and_then(|pending| matching_snapshot(message, pending, Observation::Observed))?;
        let followup = messages
            .iter()
            .position(|candidate| std::ptr::eq(candidate, message))
            .and_then(|index| observed.diagnostic_followup(&messages[..index], root))?;
        followup.observed_comparison(&command, cwd, frame)?;
        Some(followup)
    }

    pub(in crate::tui::agent) fn diagnostic_followup(
        &self,
        messages: &[Value],
        root: Option<&str>,
    ) -> Option<DiagnosticFollowup> {
        let root = root.filter(|r| !r.is_empty()).map(Path::new)?;
        let focus = self.pending.as_ref()?;
        if focus.observation != Observation::Observed || focus.location != LocationEvidence::Current
        {
            return None;
        }
        let mut cycle: Option<Cycle<'_>> = None;
        let mut first_read_just_returned = false;
        let mut source_read_just_returned = false;
        let mut started_repair = false;
        let mut selected_source_read = false;
        let requirements =
            super::super::requirement_proof::parse(crate::task_origin::root_user_text(messages))
                .ok()
                .flatten();
        let panic_line = root
            .to_str()
            .and_then(|root| focus.rust_panic_site(root).map(|(_, line)| line));
        for (call, message) in correlated_results(messages) {
            first_read_just_returned = false;
            source_read_just_returned = false;
            let output = message["content"].as_str().unwrap_or_default();
            if !exec_may_have_run(output) || output.starts_with("Awaiting approval") {
                continue;
            }
            if matches!(
                call.name.as_str(),
                "exec" | "write_file" | "patch_file" | "apply_diff"
            ) {
                started_repair |= file_edit_succeeded(&call.name, output);
                let previous = cycle.take();
                if call.name == "exec"
                    && exec_outcome(output) == Some(false)
                    && exec_cwd(output).map(Path::new) == Some(root)
                    && super::super::parse_exec_command_from_args(&call.arguments)
                        .is_some_and(|command| command == focus.check)
                    && matching_snapshot(message, focus, Observation::AwaitingRead).is_some()
                {
                    if let Some(output) = comparable_output(output) {
                        let same = previous.filter(|previous| {
                            previous.first_read.is_some() && previous.output == output
                        });
                        cycle = Some(Cycle {
                            output,
                            latest_failure: call.id,
                            matching_failures: same.as_ref().map_or(1, |p| p.matching_failures + 1),
                            earlier_read_result: same
                                .as_ref()
                                .and_then(|p| p.first_read.as_ref().map(|r| r.result)),
                            earlier_failure: same.map(|p| p.latest_failure),
                            first_read: None,
                            source_read: None,
                            source_prefix: None,
                            source_windows: Vec::new(),
                        });
                    }
                }
            } else if call.name == "read_file" {
                let Some(cycle) = cycle.as_mut() else {
                    continue;
                };
                let root = root.to_str();
                let Some(path) = argument_path(&call).and_then(|path| relative_path(&path, root))
                else {
                    continue;
                };
                if !recovery_progress::successful_read(&call, output, &path, root)
                    || matching_snapshot(message, focus, Observation::Observed).is_none()
                {
                    continue;
                }
                if path != focus.path {
                    if started_repair
                        || cycle.first_read.is_none()
                        || !requirements.as_ref().is_some_and(|contract| {
                            contract.has_source_for_baseline(&path, &focus.check)
                        })
                    {
                        continue;
                    }
                    let Some(mut source) = SourceRead::complete(path.clone(), &call, output) else {
                        if cycle.source_read.is_none() {
                            if let Some(prefix) = SourcePrefix::observed(path, &call, output) {
                                cycle.source_prefix = Some(prefix);
                            }
                        }
                        continue;
                    };
                    // One first source return per task. An additional return
                    // needs an accepted Observer read with new lines in the
                    // same source, in this same failed-check cycle.
                    if let Some(previous) = &mut cycle.source_read {
                        if source.path != previous.path
                            || previous.previous_call_id.is_some()
                            || !adds_source_lines(source.lines.clone(), &cycle.source_windows)
                        {
                            continue;
                        }
                        cycle.source_windows.push(SourceWindow {
                            lines: source.lines.clone(),
                            output: source.read.result,
                        });
                        if !super::super::observer_continuation::accepted_read_result(message) {
                            continue;
                        }
                        // Keep the prefix anchored to the first, overlapping
                        // window. A gap, other intervening window or changed
                        // header makes this chain unsuitable for joining.
                        if cycle.source_windows.len() == 2
                            && previous.lines.end().checked_add(1) == Some(*source.lines.start())
                            && previous.total_bytes == source.total_bytes
                            && previous.total_lines == source.total_lines
                        {
                            source.preceding_lines = previous.preceding_lines.take();
                        }
                        source.previous_call_id = Some(previous.read.call_id.clone());
                    } else {
                        if selected_source_read {
                            continue;
                        }
                        source.preceding_lines = cycle
                            .source_prefix
                            .take()
                            .and_then(|prefix| prefix.adjoining(&source));
                        cycle.source_windows.push(SourceWindow {
                            lines: source.lines.clone(),
                            output: source.read.result,
                        });
                    }
                    cycle.source_read = Some(source);
                    selected_source_read = true;
                    source_read_just_returned = true;
                    continue;
                }
                if panic_line
                    .is_some_and(|line| !read_range::covers_line(&call.arguments, output, line))
                {
                    continue;
                }

                let prior = cycle
                    .first_read
                    .as_ref()
                    .map(|read| read.result)
                    .or(cycle.earlier_read_result);
                let different_read = prior.is_some_and(|prior| prior != output);
                if different_read {
                    cycle.earlier_failure = None;
                    cycle.matching_failures = 1;
                    cycle.earlier_read_result = None;
                    cycle.first_read = None;
                }
                if cycle.first_read.is_none() {
                    cycle.first_read = Some(Read {
                        call_id: call.id,
                        result: output,
                    });
                    // A different window updates the diagnosis for this
                    // failure. It does not start another Observer turn.
                    first_read_just_returned = !different_read;
                }
            }
        }
        let cycle = cycle?;
        let read = cycle.first_read?;
        let (unittest_comparison, reported_subtests, process_rejection) =
            match unittest_comparison::project(
                &focus.check,
                &focus.path,
                &cycle.output,
                root,
                Some(read.result),
            ) {
                Some(unittest_comparison::Diagnosis::Comparison(probe)) => {
                    (Some(probe), None, None)
                }
                Some(unittest_comparison::Diagnosis::Subtests(cases)) => (None, Some(cases), None),
                Some(unittest_comparison::Diagnosis::ProcessRejection(rejection)) => {
                    (None, None, Some(rejection))
                }
                None => (None, None, None),
            };
        let unchanged_after_patch = reported_subtests.as_ref().and_then(|cases| {
            cases.unchanged_after_patch(
                messages,
                &focus.check,
                &focus.path,
                root,
                &cycle.latest_failure,
                requirements.as_ref()?,
            )
        });
        let source_repair = cycle
            .source_read
            .map(|source| SourceRepair::from_read(source, read.result, cycle.source_windows));
        if cycle.earlier_failure.is_none()
            && unittest_comparison.is_none()
            && reported_subtests.is_none()
            && process_rejection.is_none()
            && source_repair.is_none()
        {
            return None;
        }
        // The colon separates native selections from every valid user-declared ID.
        // A new failure or workspace must select its own current command.
        let comparison_check_id = unittest_comparison.as_ref().map(|comparison| {
            let input = format!(
                "{}\0{}\0{}",
                root.display(),
                cycle.latest_failure,
                comparison.command()
            );
            format!("unittest:{:016x}", crate::tui::agent::hash_text(&input))
        });
        Some(DiagnosticFollowup {
            comparison_check_id,
            failed_check: focus.check.clone(),
            failure_path: focus.path.clone(),
            earlier_failure_call_id: cycle.earlier_failure,
            latest_failure_call_id: cycle.latest_failure,
            diagnostic_read_call_id: read.call_id,
            matching_failures: cycle.matching_failures,
            diagnostic: focus.diagnostic.clone(),
            unittest_comparison,
            reported_subtests,
            process_rejection,
            unchanged_after_patch,
            source_repair,
            first_read_just_returned,
            source_read_just_returned,
        })
    }
}

fn matching_snapshot(
    message: &Value,
    focus: &FailureFocus,
    observation: Observation,
) -> Option<RecoveryFocus> {
    if message[METADATA_KEY]["version"] != 2 {
        return None;
    }
    native_snapshot(message).filter(|snapshot| {
        snapshot.pending.as_ref().is_some_and(|pending| {
            pending.check == focus.check
                && pending.path == focus.path
                && pending.diagnostic == focus.diagnostic
                && pending.location == LocationEvidence::Current
                && pending.observation == observation
        })
    })
}

fn comparable_output(output: &str) -> Option<String> {
    if output.len() > MAX_COMPARABLE_BYTES {
        return None;
    }
    let mut lines = output.lines().peekable();
    let mut body = String::with_capacity(output.len());
    let mut clipped = false;
    let unittest_failure = output
        .lines()
        .any(|line| line.starts_with("FAILED (failures="));
    while let Some(line) = lines.next() {
        // A duration can shift the start of the clipped tail by one byte.
        // Discard padding before the comparison operator at that boundary.
        let tail = line.trim_start_matches(' ');
        let line = if clipped && unittest_failure && tail.starts_with("!= ") {
            tail
        } else {
            line
        };
        clipped = line == "[... output omitted ...]";
        // Unittest prints elapsed time just before the final status.
        let stable = unittest_timing_prefix(line).filter(|_| {
            let mut rest = lines.clone();
            rest.next() == Some("") && rest.next().is_some_and(|line| line.starts_with("FAILED ("))
        });
        body.push_str(stable.unwrap_or(line));
        body.push('\n');
    }
    Some(body)
}

fn unittest_timing_prefix(line: &str) -> Option<&str> {
    let (prefix, elapsed) = line.strip_prefix("Ran ")?.split_once(" in ")?;
    let count = prefix
        .strip_suffix(" tests")
        .or_else(|| prefix.strip_suffix(" test"))?;
    count.parse::<usize>().ok()?;
    let elapsed = elapsed.strip_suffix('s')?;
    if elapsed.is_empty() || !elapsed.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    elapsed.parse::<f64>().ok()?;
    line.split_once(" in ").map(|(prefix, _)| prefix)
}

#[cfg(test)]
#[path = "diagnostic_followup_tests.rs"]
mod tests;
