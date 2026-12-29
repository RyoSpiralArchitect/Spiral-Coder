//! Attach the printed operands of a Rust assertion to the matching failure
//! site. Keep left/right order. Neither side is assumed to be the oracle.
use super::{
    baseline_failure, panic_name, recovery_progress,
    recovery_snapshot::numbered_correlated_results, relative_path, AuthoredTestFailure, Site,
};
use crate::tui::agent::requirement_proof::{self, AuthoredTests};
use serde::Serialize;
use serde_json::Value;

#[path = "json_keys.rs"]
mod json_keys;

#[path = "repeated_input.rs"]
mod repeated_input;

#[path = "fixture_rows.rs"]
mod fixture_rows;

#[path = "assertion_capture.rs"]
mod capture;

#[cfg(test)]
#[path = "assertion_tests.rs"]
mod tests;

#[derive(Debug, Serialize)]
pub(super) struct Comparison {
    check_call_id: String,
    left: String,
    right: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    key_difference: Option<json_keys::Difference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) input_omissions: Option<fixture_rows::Omissions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    repeated_input: Option<repeated_input::Control>,
}

impl AuthoredTestFailure {
    pub(in crate::tui::agent) fn has_next_lookup(&self) -> bool {
        self.sites
            .iter()
            .filter_map(|s| s.assertion.as_ref())
            .filter_map(|a| a.input_omissions.as_ref())
            .any(|o| o.next_lookup_to_check.is_some())
    }
}

// Keep short, non-string scalars only. Do not copy fixture contents, panic
// messages or a partial multi-line value into the comparison.
fn scalar(value: &str) -> Option<&str> {
    if matches!(
        value,
        "Null" | "false" | "true" | "Bool(false)" | "Bool(true)"
    ) {
        return Some(value);
    }
    let number = value
        .strip_prefix("Number(")
        .and_then(|v| v.strip_suffix(')'))
        .unwrap_or(value);
    (number.len() <= 24 && number.parse::<i128>().is_ok()).then_some(value)
}

fn operands<'a>(
    lines: &[&'a str],
    site: &Site,
    path: &str,
    root: &str,
) -> Option<(&'a str, &'a str)> {
    let name = site.test_name.as_deref()?;
    let mut matching = lines.windows(4).filter(|block| {
        panic_name(block[0]) == Some(name)
            && baseline_failure::rust_location(block[0]).is_some_and(|(file, line)| {
                line == site.line && relative_path(file, Some(root)).as_deref() == Some(path)
            })
            && block[1] == "assertion `left == right` failed"
    });
    let block = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    Some((
        scalar(block[2].trim_start().strip_prefix("left: ")?)?,
        scalar(block[3].trim_start().strip_prefix("right: ")?)?,
    ))
}

pub(super) fn attach(
    failure: &mut AuthoredTestFailure,
    messages: &[Value],
    root: &str,
    tests: &AuthoredTests,
) {
    failure.include_source(tests);
    if !failure.path.ends_with(".rs") || !failure.sites.iter().any(|s| s.test_name.is_some()) {
        return;
    }
    // A previous run of the same command can have the same location and
    // different operands. Use the latest owned failure, even if clipped.
    let Some((failed_step, check, result, focus)) = numbered_correlated_results(messages)
        .filter_map(|(step, call, message)| {
            let pending = recovery_progress::owned_failure(&call, message, Some(root))?;
            (pending.check == failure.check).then_some((step, call, message, pending))
        })
        .last()
    else {
        return;
    };
    if check.name != "exec" || focus.path != failure.path || focus.diagnostic != failure.diagnostic
    {
        return;
    }
    let Some(output) = result["content"].as_str().filter(|s| s.len() <= 65536) else {
        return;
    };
    if result.get("rust_assertion_rows").is_some() {
        capture::restore(failure, result, root, &check.id);
        failure.include_source(tests);
    } else {
        // The native digest repeats headers and can omit operands. Only match
        // complete blocks in one stream, including for older session formats.
        let lines: Vec<_> = output
            .lines()
            .skip_while(|line| !matches!(*line, "stdout:" | "stdout (tail):" | "stderr:"))
            .collect();
        for site in &mut failure.sites {
            let Some((left, right)) = operands(&lines, site, &failure.path, root) else {
                continue;
            };
            site.assertion = Some(Comparison {
                check_call_id: check.id.clone(),
                left: left.into(),
                right: right.into(),
                key_difference: None,
                input_omissions: None,
                repeated_input: None,
            });
        }
    }
    let task = crate::task_origin::root_user_text(messages);
    fixture_rows::attach(&mut failure.sites, tests, root, &failure.path, task);
    let compare_keys = failure
        .sites
        .iter()
        .filter_map(|s| s.assertion.as_ref())
        .any(|a| {
            a.left == "Null"
                || a.input_omissions
                    .as_ref()
                    .is_some_and(|o| o.adjacent.is_some())
        });
    if !compare_keys {
        return;
    }
    let sources = requirement_proof::source_paths(task);
    let mut latest = None;
    // Keep an occurrence boundary, since a call ID can be reused on resume.
    for (step, call, message) in numbered_correlated_results(messages) {
        if step <= failed_step || call.name != "read_file" {
            continue;
        }
        let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
            continue;
        };
        let Some(path) = args["path"]
            .as_str()
            .and_then(|p| relative_path(p, Some(root)))
        else {
            continue;
        };
        if sources.contains(&path) && path.ends_with(".rs") {
            latest = Some((call.id, path, args, message));
        }
    }
    let Some((id, path, args, message)) = latest else {
        return;
    };
    if let Some(output) = message["content"].as_str() {
        json_keys::attach(&mut failure.sites, root, &id, &path, &args, output);
    }
}
