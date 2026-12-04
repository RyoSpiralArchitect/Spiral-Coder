//! Project the remaining guide and exact checks after a native artifact edit.
use super::current_read;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Serialize)]
pub(super) struct Closeout<'a> {
    changed_artifact_path: String,
    change_call_id: &'a str,
    document_path: &'a str,
    current_read: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    mandatory_prerequisite: Option<Prerequisite<'a>>,
    post_edit_checks: Vec<&'a str>,
    more_post_edit_checks: usize,
    minimum_request_shortfall: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    shortfall_if_document_anchor_requires_read: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Prerequisite<'a> {
    ReadFile { path: &'a str },
    Recheck { command: &'a str },
}

pub(super) fn project(packet: &Value) -> Option<Closeout<'_>> {
    let work = &packet["task_obligations"];
    let requirements = &work["task_requirements"];
    let budget = &packet["work_budget"];
    if requirements["declared"] != true
        || !requirements["pending_baselines"].as_array()?.is_empty()
        || work["report_repair"].is_object()
        || matches!(
            budget["next_coder_turn"].as_str(),
            Some("report_only" | "exhausted")
        )
        || packet["approval_signals"]["rejections"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
    {
        return None;
    }
    let [document] = requirements["pending_artifact_paths"]
        .as_array()?
        .as_slice()
    else {
        return None;
    };
    let document = document.as_str()?;
    let root = packet["tool_root"].as_str();
    let artifact_rows: Vec<_> = requirements["requirements"]
        .as_array()?
        .iter()
        .flat_map(|row| {
            row["requirement"]["artifacts"]
                .as_array()
                .into_iter()
                .flatten()
        })
        .collect();
    let mut document_rows = artifact_rows.iter().filter(|row| row["path"] == document);
    if document_rows.next()?["kind"] != "documentation"
        || document_rows.any(|row| row["kind"] != "documentation")
    {
        return None;
    }

    let actions = packet["execution_evidence"]["actions"].as_array()?;
    if actions.iter().any(|row| {
        row["result"]
            .as_str()
            .is_some_and(|result| result.starts_with("Awaiting approval"))
    }) {
        return None;
    }
    let (changed_artifact_path, change_call_id) = actions.iter().rev().find_map(|row| {
        if row["freshness"] != "current"
            || row["executed"] != true
            || row["edit_outcome"] != "changed"
        {
            return None;
        }
        let path = crate::task_scope::relative_path(row["arguments"]["path"].as_str()?, root)?;
        if path == document
            || !artifact_rows
                .iter()
                .any(|artifact| artifact["path"] == path && artifact["kind"] != "documentation")
        {
            return None;
        }
        Some((path, row["call_id"].as_str()?))
    })?;

    let mut seen = BTreeSet::new();
    let mut post_edit_checks: Vec<_> = work["required_exact_checks"]
        .as_array()?
        .iter()
        .chain(work["pending_exact_checks"].as_array()?)
        .map(Value::as_str)
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .filter(|command| seen.insert(*command))
        .collect();
    if post_edit_checks.is_empty() {
        return None;
    }
    let more_post_edit_checks = post_edit_checks.len().saturating_sub(4);
    post_edit_checks.truncate(4);

    let mandatory_prerequisite = work["required_diagnostic_read"]["path"]
        .as_str()
        .map(|path| Prerequisite::ReadFile { path })
        .or_else(|| {
            work["required_recheck"]
                .as_str()
                .map(|command| Prerequisite::Recheck { command })
        });
    let document_is_diagnostic_target = matches!(
        &mandatory_prerequisite,
        Some(Prerequisite::ReadFile { path }) if *path == document
    );
    let current_read = current_read(packet, document);
    let remaining = budget["next_coder_requests"].as_u64()?;
    let floor = work["minimum_delivery"]["minimum_coder_requests"]
        .as_u64()?
        .saturating_add(u64::from(mandatory_prerequisite.is_some()));
    let shortfall_if_document_anchor_requires_read =
        (current_read["native_excerpt"] != "full_file" && !document_is_diagnostic_target)
            .then(|| floor.saturating_add(1).saturating_sub(remaining));
    Some(Closeout {
        changed_artifact_path,
        change_call_id,
        document_path: document,
        current_read,
        mandatory_prerequisite,
        post_edit_checks,
        more_post_edit_checks,
        minimum_request_shortfall: floor.saturating_sub(remaining),
        shortfall_if_document_anchor_requires_read,
    })
}
