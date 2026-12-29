//! Route a declared integration test back to the failure it can diagnose.
use super::{FailureFocus, LocationEvidence, Observation, RecoveryFocus};
use crate::file_tools::read_range;
use crate::streaming::ToolCallData;
use serde_json::Value;
#[path = "recovery_integration_manifest.rs"]
mod manifest;

#[derive(PartialEq)]
enum CargoTest<'a> {
    Suite,
    Integration(&'a str),
}

fn target_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn cargo_test(command: &str) -> Option<CargoTest<'_>> {
    if command.contains(['\n', '\r']) {
        return None;
    }
    let mut args = command.split_ascii_whitespace();
    if args.next()? != "cargo" || args.next()? != "test" {
        return None;
    }
    let mut target = CargoTest::Suite;
    while let Some(arg) = args.next() {
        match arg {
            "-q" | "--quiet" | "--locked" | "--offline" | "--frozen" => {}
            "--test" if target == CargoTest::Suite => {
                target = CargoTest::Integration(args.next().filter(|name| target_name(name))?)
            }
            "2>&1" if args.next().is_none() => break,
            _ => return None,
        }
    }
    Some(target)
}

fn conventional_target(failure: &FailureFocus) -> Option<&str> {
    let relative = failure.path.strip_prefix("tests/")?;
    let name = relative
        .strip_suffix("/main.rs")
        .or_else(|| relative.strip_suffix(".rs"))?;
    target_name(name).then_some(name)
}

const RERUN: &str = "error: test failed, to rerun pass `";

fn selector(line: &str) -> Option<&str> {
    line.trim().strip_prefix(RERUN)?.strip_suffix('`')
}

pub(super) fn suite_diagnostic(check: &str, output: &str, summary: String) -> String {
    if cargo_test(check) != Some(CargoTest::Suite) {
        return summary;
    }
    let mut reported = output.lines().filter_map(selector);
    let Some(first) = reported.next() else {
        return summary;
    };
    let selected = if first.len() <= 120 && !reported.any(|other| other != first) {
        first
    } else {
        "ambiguous"
    };
    if summary.split(" | ").find_map(selector) == Some(selected) {
        return summary;
    }
    format!("{RERUN}{selected}` | {summary}")
        .chars()
        .take(512)
        .collect()
}

fn integration_target<'a>(failure: &'a FailureFocus, messages: &[Value]) -> Option<&'a str> {
    if let Some(rerun) = failure.diagnostic.split(" | ").find_map(selector) {
        return rerun.strip_prefix("--test ");
    }
    // Older snapshots retained the panic but sometimes dropped Cargo's footer.
    // A complete native read for this failure can identify a test defined in
    // the conventional target. A helper's filename alone cannot do that.
    let name = conventional_target(failure)?;
    if !manifest::has_default_targets(messages, &failure.check) {
        return None;
    }
    let cases: Vec<_> = failure
        .diagnostic
        .split(" | ")
        .filter_map(|line| {
            let (case, site) = line.strip_prefix("thread '")?.split_once('\'')?;
            site.contains("panicked at ").then_some(case)
        })
        .collect();
    if cases.is_empty() {
        return None;
    }
    for (call, message) in super::correlated_results(messages) {
        if call.name != "read_file" {
            continue;
        }
        let Some(state) = super::native_snapshot(message) else {
            continue;
        };
        if !state.pending.as_ref().is_some_and(|p| {
            p.check == failure.check && p.path == failure.path && p.diagnostic == failure.diagnostic
        }) {
            continue;
        }
        let Some(body) = message["content"]
            .as_str()
            .filter(|s| read_range::full_snapshot(s))
        else {
            continue;
        };
        let Some((header, source)) = body.split_once('\n') else {
            continue;
        };
        let Some((lines, bytes, "")) = read_range::header_counts(&failure.path, header) else {
            continue;
        };
        let Some(source) = read_range::complete_body(&failure.path, source, lines, bytes) else {
            continue;
        };
        let tests = crate::tui::agent::requirement_proof::test_names(&failure.path, source);
        if cases
            .iter()
            .all(|case| tests.iter().any(|test| test == case))
        {
            return Some(name);
        }
    }
    None
}

impl RecoveryFocus {
    pub(in crate::tui::agent) fn is_configured_suite(&self, configured: Option<&str>) -> bool {
        configured.is_some_and(|command| {
            self.check_matches(command) && cargo_test(command) == Some(CargoTest::Suite)
        })
    }

    pub(in crate::tui::agent) fn integration_probe<'a>(
        &self,
        pending: &'a [String],
        configured: Option<&str>,
        messages: &[Value],
    ) -> Option<&'a str> {
        let focus = self.pending.as_ref()?;
        if focus.observation != Observation::RepairAttempted
            || focus.location != LocationEvidence::Current
            || !self.is_configured_suite(configured)
            || pending.iter().any(|cmd| self.check_matches(cmd))
        {
            return None;
        }
        let target = CargoTest::Integration(integration_target(focus, messages)?);
        pending
            .iter()
            .find(|cmd| cargo_test(cmd).as_ref() == Some(&target))
            .map(String::as_str)
    }
}

#[derive(Default)]
pub(in crate::tui::agent) struct RecoveryWorkspace<'a> {
    pub pending_checks: &'a [String],
    pub root: Option<&'a str>,
    pub cwd: Option<&'a str>,
    pub messages: &'a [Value],
}

impl RecoveryWorkspace<'_> {
    pub(in crate::tui::agent) fn allows_probe(
        &self,
        focus: &RecoveryFocus,
        call: &ToolCallData,
        configured: Option<&str>,
    ) -> bool {
        if call.name != "exec" {
            return false;
        }
        let (Some(root), Some(probe)) = (
            self.root,
            focus.integration_probe(self.pending_checks, configured, self.messages),
        ) else {
            return false;
        };
        let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
            return false;
        };
        if args["command"].as_str() != Some(probe)
            || args.get("cwd").is_some_and(|s| !s.is_string())
        {
            return false;
        }
        let (cwd, note) = crate::tui::agent::exec_dispatch::resolve_cwd(
            args["cwd"].as_str(),
            self.cwd,
            Some(root),
        );
        let canonical_root = crate::exec::execution_cwd(Some(root)).ok().flatten();
        note.is_none() && canonical_root.is_some() && cwd == canonical_root
    }
}

pub(in crate::tui::agent) fn marked_absent_declared_artifact(message: &Value) -> bool {
    message[super::METADATA_KEY]["absent_declared_artifact"] == true
}

pub(in crate::tui::agent) fn latest_read_needs_diagnosis(
    messages: &[Value],
    root: Option<&str>,
    configured: Option<&str>,
) -> bool {
    let Some((call, message)) = super::correlated_results(messages)
        .filter(|(_, m)| {
            m["content"]
                .as_str()
                .is_some_and(crate::execution_evidence::exec_may_have_run)
        })
        .last()
    else {
        return false;
    };
    let output = message["content"].as_str().unwrap_or_default();
    if call.name != "read_file"
        || !output.starts_with("ERROR")
        || marked_absent_declared_artifact(message)
    {
        return false;
    }
    let Some(path) = super::argument_path(&call) else {
        return true;
    };
    if root.is_some() {
        return !crate::tui::agent::requirement_proof::absent_declared_artifact(
            messages, configured, &path, root,
        );
    }
    // Older reads have no exemption marker. A native missing-file error on a
    // still-declared output retains the historical creation path during projection.
    !(output.contains("No such file or directory")
        && crate::tui::agent::requirement_proof::project(messages, configured)
            .pending_artifact_paths
            .iter()
            .any(|p| p.trim_start_matches("./") == path.trim_start_matches("./")))
}
