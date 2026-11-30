//! Locate other uses of a symbol visible in the preceding partial read.
use super::{meta_harness::ObservationWindow, recovery_focus, ToolCallData};
use serde_json::Value;

pub(super) fn can_locate(task: &[Value], call: &ToolCallData, history: &ObservationWindow) -> bool {
    if call.name != "search_files" {
        return false;
    }
    let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
        return false;
    };
    let Some(file) = args["dir"]
        .as_str()
        .and_then(|p| crate::task_scope::relative_path(p, None))
    else {
        return false;
    };
    let Some(symbol) = args["pattern"].as_str() else {
        return false;
    };
    if !(2..=96).contains(&symbol.len())
        || !symbol.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        || !symbol
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return false;
    }
    let Some((read, row)) = recovery_focus::correlated_results(task).last() else {
        return false;
    };
    if read.name != "read_file"
        || !task
            .iter()
            .rfind(|m| m["role"] == "tool")
            .is_some_and(|last| std::ptr::eq(last, row))
    {
        return false;
    }
    let Ok(read_args) = serde_json::from_str::<Value>(&read.arguments) else {
        return false;
    };
    if read_args["path"]
        .as_str()
        .and_then(|p| crate::task_scope::relative_path(p, None))
        .as_ref()
        != Some(&file)
    {
        return false;
    }
    let Some((header, body)) = row["content"].as_str().and_then(|s| s.split_once('\n')) else {
        return false;
    };
    if header.contains("[pruned ")
        || !crate::file_tools::read_range::matches_range_header(&read.arguments, header)
    {
        return false;
    }
    let body = body.split("\n[…truncated").next().unwrap_or_default();
    let insensitive = args["case_insensitive"].as_bool().unwrap_or(false);
    let shown = body
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w == symbol || (insensitive && w.eq_ignore_ascii_case(symbol)));
    shown
        && !history.by_command.keys().any(|key| {
            serde_json::from_str::<Value>(key).ok().is_some_and(|a| {
                a[0] == "search_files"
                    && a[1]
                        .as_str()
                        .and_then(|p| crate::task_scope::relative_path(p, None))
                        .as_ref()
                        == Some(&file)
            })
        })
}
