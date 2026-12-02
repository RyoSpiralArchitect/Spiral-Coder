//! Route a declared integration test back to the failure it can diagnose.
use super::{FailureFocus, LocationEvidence, Observation, RecoveryFocus};
use crate::streaming::ToolCallData;
use serde_json::Value;
use std::path::Path;

#[derive(PartialEq)]
enum CargoTest<'a> {
    Suite,
    Integration(&'a str),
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
            "--test" if target == CargoTest::Suite => target = CargoTest::Integration(args.next()?),
            "2>&1" if args.next().is_none() => break,
            _ => return None,
        }
    }
    Some(target)
}

fn integration_target(failure: &FailureFocus) -> Option<&str> {
    let relative = failure.path.strip_prefix("tests/")?;
    let name = relative
        .strip_suffix("/main.rs")
        .or_else(|| relative.strip_suffix(".rs"))?;
    (!name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
    .then_some(name)
}

impl RecoveryFocus {
    pub(in crate::tui::agent) fn integration_probe<'a>(
        &self,
        pending: &'a [String],
        configured: Option<&str>,
    ) -> Option<&'a str> {
        let focus = self.pending.as_ref()?;
        if focus.observation != Observation::RepairAttempted
            || focus.location != LocationEvidence::Current
            || configured?.trim() != focus.check
            || cargo_test(&focus.check)? != CargoTest::Suite
            || pending.iter().any(|cmd| self.check_matches(cmd))
        {
            return None;
        }
        let target = CargoTest::Integration(integration_target(focus)?);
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
            focus.integration_probe(self.pending_checks, configured),
        ) else {
            return false;
        };
        let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
            return false;
        };
        let cwd = match args.get("cwd") {
            None => self.cwd.unwrap_or(root),
            Some(Value::String(s)) if s == "." => self.cwd.unwrap_or(root),
            Some(Value::String(s)) => s.as_str(),
            _ => return false,
        };
        args["command"].as_str() == Some(probe) && Path::new(cwd) == Path::new(root)
    }
}
