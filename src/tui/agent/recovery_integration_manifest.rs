//! Match a legacy failure only when native receipts establish conventional Cargo targets.
use super::super::{is_prescribed_formatter, recovery_snapshot::numbered_correlated_results};
use crate::execution_evidence::{exec_may_have_run, file_edit_succeeded};
use crate::file_tools::read_range;
use crate::tui::agent::{parse_exec_command_from_args, task_harness::benchmark_proof};
use serde_json::Value;

pub(super) fn has_default_targets(messages: &[Value], suite: &str) -> bool {
    let required = benchmark_proof::required_commands(crate::task_origin::root_user_text(messages));
    let task = crate::task_origin::current_task_messages(messages);
    let mut manifest = None;
    let mut last = 0;
    for (step, call, message) in numbered_correlated_results(task) {
        if step != last + 1 {
            manifest = None;
        }
        last = step;
        let result = message["content"].as_str().unwrap_or_default();
        if call.name == "exec" {
            if manifest.is_some() && exec_may_have_run(result) {
                let command = parse_exec_command_from_args(&call.arguments).unwrap_or_default();
                // These receipts are attached by the runtime after validating
                // the registered unittest comparison or disposable fixture probe.
                let diagnostic = &message["recovery_focus"];
                if !is_prescribed_formatter(&command)
                    && !diagnostic["comparison"].is_object()
                    && !diagnostic["fixture_measurement"].is_object()
                    && benchmark_proof::exec_invalidates_proof(&command, &required, Some(suite))
                {
                    manifest = None;
                }
            }
            continue;
        }
        let args = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
        let path = args["path"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches("./");
        if path != "Cargo.toml" && !path.ends_with("/Cargo.toml") {
            continue;
        }
        if file_edit_succeeded(&call.name, result) {
            manifest = None;
        } else if call.name == "read_file" {
            if let Some((header, body)) = result.split_once('\n') {
                if let Some((lines, bytes, "")) = read_range::header_counts("Cargo.toml", header) {
                    manifest = read_range::complete_body("Cargo.toml", body, lines, bytes);
                }
            }
        }
    }
    if last != task.iter().filter(|row| row["role"] == "tool").count() {
        return false;
    }
    let Some(data) = manifest.and_then(|s| s.parse::<toml::Table>().ok()) else {
        return false;
    };
    let Some(package) = data.get("package").and_then(toml::Value::as_table) else {
        return false;
    };
    package
        .get("edition")
        .and_then(toml::Value::as_str)
        .is_some_and(|e| matches!(e, "2018" | "2021" | "2024"))
        && package
            .get("autotests")
            .is_none_or(|auto| auto.as_bool() == Some(true))
        && !package.contains_key("workspace")
        && !data.contains_key("workspace")
        && ["test", "bin", "lib", "example", "bench"]
            .iter()
            .all(|key| !data.contains_key(*key))
}
