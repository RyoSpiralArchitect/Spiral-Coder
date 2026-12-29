//! Preserve short scalar comparisons before the native stderr excerpt clips
//! its middle. The stored rows have no authority over the recovery target.
use super::{baseline_failure, operands, panic_name, relative_path, requirement_proof, scalar};
use super::{AuthoredTestFailure, Comparison, Site};
use crate::tui::agent::{failure_diagnostics, recovery_focus::RecoveryFocus};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const LIMIT: usize = 4;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    name: String,
    line: usize,
    left: String,
    right: String,
}

fn sites(message: &Value, path: &str, root: &str) -> Vec<Site> {
    let Some(headers) = message["content"]
        .as_str()
        .and_then(failure_diagnostics::retained_digest_lines)
    else {
        return Vec::new();
    };
    let mut sites = headers
        .into_iter()
        .filter_map(|header| {
            let name = panic_name(header)?;
            let (file, line) = baseline_failure::rust_location(header)?;
            if !(1..=128).contains(&name.len()) || relative_path(file, Some(root))? != path {
                return None;
            }
            Some(Site {
                line,
                test_name: Some(name.to_owned()),
                kind: "test_panic",
                assertion: None,
                current_source_line: None,
            })
        })
        .collect::<Vec<_>>();
    sites.sort_by_key(|s| s.line);
    sites.truncate(LIMIT);
    sites
}

impl RecoveryFocus {
    pub(in crate::tui::agent) fn retain_assertion_rows(
        &self,
        messages: &[Value],
        message: &mut Value,
        root: &str,
        stdout: &str,
        stderr: &str,
    ) {
        let Some(focus) = self.pending.as_ref() else {
            return;
        };
        if !focus.path.ends_with(".rs")
            || stdout.len().saturating_add(stderr.len()) > 128 * 1024
            || !requirement_proof::parse(crate::task_origin::root_user_text(messages))
                .ok()
                .flatten()
                .is_some_and(|c| c.names_test(&focus.path))
        {
            return;
        }
        let sites = sites(message, &focus.path, root);
        if sites.len() < 2 {
            return;
        }
        let lines: Vec<_> = stdout.lines().chain([""]).chain(stderr.lines()).collect();
        let rows: Vec<_> = sites
            .into_iter()
            .filter_map(|site| {
                let (left, right) = operands(&lines, &site, &focus.path, root)?;
                Some(Row {
                    name: site.test_name?,
                    line: site.line,
                    left: left.into(),
                    right: right.into(),
                })
            })
            .collect();
        if !rows.is_empty() {
            message["rust_assertion_rows"] = serde_json::json!(rows);
        }
    }
}

pub(super) fn restore(failure: &mut AuthoredTestFailure, result: &Value, root: &str, id: &str) {
    let Some(raw) = result["rust_assertion_rows"]
        .as_array()
        .filter(|a| a.len() <= LIMIT)
    else {
        return;
    };
    for mut site in sites(result, &failure.path, root) {
        let mut matches = raw
            .iter()
            .filter(|v| v["line"] == site.line && v["name"].as_str() == site.test_name.as_deref());
        let Some(value) = matches.next() else {
            continue;
        };
        if matches.next().is_some() {
            continue;
        }
        let Ok(row) = serde_json::from_value::<Row>(value.clone()) else {
            continue;
        };
        if scalar(&row.left).is_none() || scalar(&row.right).is_none() {
            continue;
        }
        site.assertion = Some(Comparison {
            check_call_id: id.into(),
            left: row.left,
            right: row.right,
            key_difference: None,
            input_omissions: None,
            repeated_input: None,
        });
        if let Some(old) = failure
            .sites
            .iter_mut()
            .find(|s| s.line == site.line && s.test_name == site.test_name)
        {
            old.assertion = site.assertion;
        } else if failure.sites.len() < LIMIT {
            failure.sites.push(site);
        }
    }
}
