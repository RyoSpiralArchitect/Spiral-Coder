//! Human-task requirements, independent of the model's editable plan.
//! Derived entirely from the root request and correlated native exchanges.
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

mod authored_tests;
pub(super) use authored_tests::AuthoredTests;
mod cargo_test_setup;
pub(super) use cargo_test_setup::CargoTestSetup;
mod test_closeout;
pub(super) use test_closeout::blocked_test_cases;
pub(super) use test_closeout::test_names;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Contract {
    version: u32,
    pub requirements: Vec<Requirement>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Requirement {
    id: String,
    description: String,
    pub artifacts: Vec<Artifact>,
    pub checks: Vec<Check>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Artifact {
    pub path: String,
    kind: ArtifactKind,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ArtifactKind {
    Source,
    Test,
    Documentation,
    Spec,
}

impl Contract {
    pub(super) fn names_test(&self, path: &str) -> bool {
        self.requirements
            .iter()
            .flat_map(|r| &r.artifacts)
            .any(|a| a.path == path && matches!(a.kind, ArtifactKind::Test))
    }

    pub(super) fn has_baseline_failure(&self) -> bool {
        self.requirements
            .iter()
            .flat_map(|r| &r.checks)
            .any(|check| check.baseline_failure)
    }

    pub(super) fn has_source_for_baseline(&self, path: &str, command: &str) -> bool {
        self.requirements.iter().any(|requirement| {
            requirement.has_source(path)
                && requirement
                    .checks
                    .iter()
                    .any(|check| check.baseline_failure && check.command == command)
        })
    }

    pub(super) fn declares_only_markdown_document(&self, path: &str) -> bool {
        let mut declared = self
            .requirements
            .iter()
            .flat_map(|r| &r.artifacts)
            .filter(|a| a.path == path);
        declared.next().is_some_and(Artifact::is_markdown_document)
            && declared.all(Artifact::is_markdown_document)
    }

    pub(super) fn names_artifact(&self, path: &str) -> bool {
        self.requirements
            .iter()
            .flat_map(|r| &r.artifacts)
            .any(|a| a.path == path.trim_start_matches("./"))
    }
}

impl Artifact {
    pub(super) fn is_markdown_document(&self) -> bool {
        matches!(self.kind, ArtifactKind::Documentation) && self.path.ends_with(".md")
    }

    pub(super) fn is_spec_named(&self, name: &str) -> bool {
        matches!(self.kind, ArtifactKind::Spec)
            && std::path::Path::new(&self.path)
                .file_name()
                .is_some_and(|file| file == name)
    }
}

impl Requirement {
    /// Preserve literal cases from an explicit test-only enumeration. Prose
    /// examples, alternatives and conditional lists keep the ordinary review.
    pub(super) fn explicit_test_cases(&self) -> Vec<&str> {
        if self.artifacts.is_empty()
            || !self
                .artifacts
                .iter()
                .all(|a| matches!(a.kind, ArtifactKind::Test))
        {
            return Vec::new();
        }
        let mut cases = Vec::new();
        for sentence in self.description.split(['.', ';', '\n']) {
            let Some(list) = sentence.trim().strip_prefix("Cover ") else {
                continue;
            };
            let Some((leading, last)) = list.rsplit_once(" and ") else {
                continue;
            };
            if !leading.contains(',') {
                continue;
            }
            let mut items: Vec<_> = leading
                .trim_end_matches(',')
                .split(',')
                .map(str::trim)
                .collect();
            items.push(last.trim());
            if !(3..=8).contains(&items.len())
                || items.iter().any(|s| {
                    s.is_empty()
                        || s.len() > 96
                        || !s
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
                        || s.split_ascii_whitespace().any(|w| {
                            matches!(
                                w.to_ascii_lowercase().as_str(),
                                "or" | "and"
                                    | "if"
                                    | "unless"
                                    | "when"
                                    | "optionally"
                                    | "example"
                                    | "examples"
                            )
                        })
                })
            {
                continue;
            }
            for item in items {
                if !cases.contains(&item) {
                    cases.push(item);
                }
            }
        }
        cases
    }

    pub(super) fn has_source(&self, path: &str) -> bool {
        self.artifacts
            .iter()
            .any(|a| a.path == path && matches!(a.kind, ArtifactKind::Source))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    pub command: String,
    #[serde(default)]
    baseline_failure: bool,
}

#[derive(Debug, Default, Serialize)]
pub(crate) struct Status {
    pub declared: bool,
    pub pending: Vec<String>,
    pub pending_baselines: Vec<String>,
    #[serde(skip)]
    baseline_receipts: BTreeMap<String, String>,
    pub pending_artifact_paths: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) document_ending: Option<DocumentEnding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) authored_tests: Option<AuthoredTests>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) cargo_test_setup: Option<CargoTestSetup>,
    requirements: Vec<Value>,
}

/// An optional read for an append to a declared document whose end is still unseen.
#[derive(Debug, Serialize)]
pub(super) struct DocumentEnding {
    read_call_id: String,
    read_file: crate::file_tools::read_range::ReadRequest,
}

fn document_ending(
    evidence: &super::evidence_packet::ExecutionPacket,
    pending_docs: &BTreeSet<String>,
) -> Option<DocumentEnding> {
    use crate::file_tools::read_range::{header_counts, matches_range_header, ReadRequest};
    if pending_docs.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    for action in evidence.current_actions().into_iter().rev() {
        if action.tool != "read_file" || action.executed != Some(true) {
            continue;
        }
        let Some(path) = action.arguments["path"].as_str() else {
            continue;
        };
        let relative = path.trim_start_matches("./");
        if !pending_docs.contains(relative)
            || !seen.insert(relative)
            || action.succeeded == Some(false)
        {
            continue;
        }
        let Some(header) = action.result.as_deref().and_then(|s| s.lines().next()) else {
            continue;
        };
        let Some((total, _, suffix)) = header_counts(path, header) else {
            continue;
        };
        let Ok(request) = serde_json::from_value::<ReadRequest>(action.arguments.clone()) else {
            continue;
        };
        if total < 13
            || !suffix.ends_with("; partial file]")
            || !matches_range_header(&action.arguments.to_string(), header)
            || !request.bounds().is_ok_and(|(_, end)| end < total)
        {
            continue;
        }
        return Some(DocumentEnding {
            read_call_id: action.call_id.clone(),
            read_file: ReadRequest {
                path: relative.to_owned(),
                start_line: Some(total - 11),
                end_line: Some(total),
            },
        });
    }
    None
}

/// Optimistic count under the one-call contract. Diagnosis and additional repairs can cost more.
#[derive(Debug, Serialize)]
pub(crate) struct DeliveryFloor {
    pub(crate) artifact_edits: usize,
    final_checks: usize,
    pub(crate) authored_reports: usize,
    pub minimum_coder_requests: usize,
}

impl Status {
    pub(crate) fn new_test_baselines(
        &self,
        messages: &[Value],
        evidence: &super::evidence_packet::ExecutionPacket,
        workspace: &str,
        old_calls: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        if self.baseline_receipts.is_empty() {
            return BTreeSet::new();
        }
        let counted: BTreeSet<_> = crate::task_origin::current_task_messages(messages)
            .iter()
            .filter(|m| super::report_counts::failed_tests_at(m, workspace))
            .filter_map(|m| m["tool_call_id"].as_str())
            .collect();
        // A second failure of the same check is not a second reproduction.
        let historical: BTreeSet<_> = evidence
            .actions
            .iter()
            .filter(|a| {
                a.tool == "exec"
                    && a.executed == Some(true)
                    && a.succeeded == Some(false)
                    && old_calls.contains(&a.call_id)
                    && counted.contains(a.call_id.as_str())
            })
            .filter_map(|a| a.arguments["command"].as_str())
            .collect();
        self.baseline_receipts
            .iter()
            .filter(|(cmd, id)| counted.contains(id.as_str()) && !historical.contains(cmd.as_str()))
            .map(|(cmd, _)| cmd.clone())
            .collect()
    }

    pub(super) fn delivery_floor(
        &self,
        required: &[String],
        pending: &[String],
    ) -> Option<DeliveryFloor> {
        if !self.declared {
            return None;
        }
        let artifact_edits = self.pending_artifact_paths.len();
        let final_checks = if artifact_edits == 0 {
            pending.len()
        } else {
            required
                .iter()
                .chain(pending)
                .collect::<BTreeSet<_>>()
                .len()
        };
        Some(DeliveryFloor {
            artifact_edits,
            final_checks,
            authored_reports: 1,
            minimum_coder_requests: artifact_edits + final_checks + 1,
        })
    }
}

// Only a standalone block in the original human task is authoritative. Quoted
// examples, model plans, runtime continuations and Observer advice cannot add one.
pub(super) fn parse(root: &str) -> Result<Option<Contract>> {
    let mut fence = None;
    let mut body = None;
    let mut closed = false;
    let mut text = String::new();
    for line in root.lines() {
        let line = line.trim();
        if (body.is_none() || closed) && super::prose_context::is_fence_line(line) {
            let marker = super::prose_context::fence_marker(line);
            if fence == Some(marker) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(marker);
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        if line == "<task_requirements>" {
            ensure!(
                body.is_none(),
                "only one task_requirements block is allowed"
            );
            body = Some(());
        } else if line == "</task_requirements>" {
            ensure!(
                body.is_some() && !closed,
                "unexpected task_requirements closing tag"
            );
            closed = true;
        } else if body.is_some() && !closed {
            text.push_str(line);
            text.push('\n');
        }
    }
    if body.is_none() {
        return Ok(None);
    }
    ensure!(closed, "unclosed task_requirements block");
    let contract: Contract =
        serde_json::from_str(&text).context("invalid task_requirements JSON")?;
    ensure!(
        contract.version == 1,
        "unsupported task_requirements version"
    );
    ensure!(
        (1..=32).contains(&contract.requirements.len()),
        "declare 1..32 requirements"
    );
    let mut ids = BTreeSet::new();
    for requirement in &contract.requirements {
        ensure!(
            !requirement.id.trim().is_empty() && ids.insert(&requirement.id),
            "requirement ids must be nonempty and unique"
        );
        ensure!(
            !requirement.description.trim().is_empty(),
            "requirement description is required"
        );
        ensure!(
            !requirement.artifacts.is_empty() && !requirement.checks.is_empty(),
            "each requirement needs artifacts and checks"
        );
        for artifact in &requirement.artifacts {
            ensure!(
                !artifact.path.is_empty()
                    && !std::path::Path::new(&artifact.path).is_absolute()
                    && artifact
                        .path
                        .split('/')
                        .all(|p| !p.is_empty() && p != "." && p != ".."),
                "artifact paths must be normalized relative paths"
            );
        }
        for check in &requirement.checks {
            ensure!(
                !check.command.trim().is_empty() && !check.command.contains(['\n', '\r']),
                "checks must be nonempty single-line commands"
            );
        }
    }
    Ok(Some(contract))
}

pub(super) fn is_declared_test_check(root: &str, command: &str, path: &str) -> bool {
    parse(root).ok().flatten().is_some_and(|contract| {
        contract.requirements.iter().any(|requirement| {
            requirement
                .checks
                .iter()
                .any(|check| check.command == command)
                && requirement.artifacts.iter().any(|artifact| {
                    artifact.path == path && matches!(artifact.kind, ArtifactKind::Test)
                })
        })
    })
}

pub(super) fn declared(root: &str) -> bool {
    !matches!(parse(root), Ok(None))
}

pub(super) fn required_commands(root: &str) -> Vec<String> {
    parse(root)
        .ok()
        .flatten()
        .into_iter()
        .flat_map(|c| c.requirements)
        .flat_map(|r| r.checks)
        .map(|c| c.command)
        .collect()
}

pub(super) fn source_paths(root: &str) -> Vec<String> {
    parse(root)
        .ok()
        .flatten()
        .into_iter()
        .flat_map(|c| c.requirements)
        .flat_map(|r| r.artifacts)
        .filter(|artifact| matches!(artifact.kind, ArtifactKind::Source))
        .map(|artifact| artifact.path)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(super) fn project(messages: &[Value], test_cmd: Option<&str>) -> Status {
    let messages = crate::task_origin::current_task_messages(messages);
    let root = crate::task_origin::root_user_text(messages);
    let contract = match parse(root) {
        Ok(None) => return Status::default(),
        Ok(Some(contract)) => contract,
        Err(error) => {
            return Status {
                declared: true,
                pending: vec![format!("Invalid task requirements: {error}")],
                ..Status::default()
            }
        }
    };
    let evidence = super::evidence_packet::project(messages, test_cmd);
    let context =
        super::exec_verification::ExecVerificationContext::from_messages(test_cmd, messages);
    let is_edit = |a: &&super::evidence_packet::ActionEvidence| {
        crate::execution_evidence::file_edit_succeeded(&a.tool, a.result.as_deref().unwrap_or(""))
    };
    let first_mutation = evidence
        .actions
        .iter()
        .filter(|a| {
            is_edit(a)
                || (a.tool == "exec"
                    && a.executed == Some(true)
                    && a.arguments["command"]
                        .as_str()
                        .is_some_and(|cmd| context.classify(cmd).kind == super::ExecKind::Action))
        })
        .filter_map(|a| a.result_step)
        .min();
    let mut status = Status {
        declared: true,
        authored_tests: authored_tests::project(&contract, &evidence.actions),
        ..Status::default()
    };
    let mut pending_docs = BTreeSet::new();
    for requirement in contract.requirements {
        let mut missing = Vec::new();
        for artifact in &requirement.artifacts {
            if !evidence.actions.iter().filter(is_edit).any(|a| {
                a.arguments["path"]
                    .as_str()
                    .map(|p| p.trim_start_matches("./"))
                    == Some(artifact.path.as_str())
            }) {
                if artifact.is_markdown_document() {
                    pending_docs.insert(artifact.path.clone());
                }
                if !status.pending_artifact_paths.contains(&artifact.path) {
                    status.pending_artifact_paths.push(artifact.path.clone());
                }
                missing.push(format!(
                    "native file edit for {:?} {}",
                    artifact.kind, artifact.path
                ));
            }
        }
        for check in &requirement.checks {
            if evidence.pending_exact_checks.contains(&check.command) {
                missing.push(format!("current successful check: {}", check.command));
            }
            if check.baseline_failure {
                let baseline = evidence.actions.iter().rev().find(|a| {
                    a.tool == "exec"
                        && a.executed == Some(true)
                        && a.arguments["command"].as_str() == Some(check.command.as_str())
                        && a.result_step
                            .is_some_and(|step| first_mutation.is_none_or(|first| step < first))
                });
                // The correlated outcome is parsed before the advisory result
                // is shortened; diagnostic prefixes may exceed that text cap.
                if let Some(receipt) = baseline.filter(|a| a.succeeded == Some(false)) {
                    status
                        .baseline_receipts
                        .insert(check.command.clone(), receipt.call_id.clone());
                } else {
                    if !status.pending_baselines.contains(&check.command) {
                        status.pending_baselines.push(check.command.clone());
                    }
                    missing.push(format!(
                        "failing baseline before the first mutation: {}",
                        check.command
                    ));
                }
            }
        }
        status.pending.extend(
            missing
                .iter()
                .map(|gap| format!("{}: {gap}", requirement.id)),
        );
        status
            .requirements
            .push(serde_json::json!({"requirement":requirement,"pending":missing}));
    }
    status.document_ending = document_ending(&evidence, &pending_docs);
    status
}

pub(super) fn is_pending_baseline(
    tc: &crate::streaming::ToolCallData,
    messages: &[Value],
    test_cmd: Option<&str>,
) -> bool {
    tc.name == "exec"
        && super::parse_exec_command_from_args(&tc.arguments).is_some_and(|command| {
            project(messages, test_cmd)
                .pending_baselines
                .contains(&command)
        })
}

/// A protocol refusal has not observed a workspace failure. Permit the first
/// human-declared baseline check after that refusal, before any mutation. A
/// real attempt (success or failure) or any edit closes this exception.
pub(super) fn is_unattempted_baseline(
    tc: &crate::streaming::ToolCallData,
    messages: &[Value],
    test_cmd: Option<&str>,
) -> bool {
    if !is_pending_baseline(tc, messages, test_cmd) {
        return false;
    }
    let evidence = super::evidence_packet::project(messages, test_cmd);
    let command = super::parse_exec_command_from_args(&tc.arguments);
    evidence.mutation_step.is_none()
        && !evidence.actions.iter().any(|action| {
            action.tool == "exec"
                && action.executed == Some(true)
                && action.arguments["command"].as_str() == command.as_deref()
        })
}

pub(super) fn mutation_issue(
    tc: &crate::streaming::ToolCallData,
    messages: &[Value],
    test_cmd: Option<&str>,
) -> Option<String> {
    let context =
        super::exec_verification::ExecVerificationContext::from_messages(test_cmd, messages);
    let mutates = matches!(tc.name.as_str(), "write_file" | "patch_file" | "apply_diff")
        || (tc.name == "exec"
            && super::parse_exec_command_from_args(&tc.arguments)
                .is_some_and(|command| context.classify(&command).kind == super::ExecKind::Action));
    if !mutates {
        return None;
    }
    let status = project(messages, test_cmd);
    if !status.pending_baselines.is_empty() {
        return Some(format!(
            "[Requirement Gate] Before editing, run these exact baseline checks on the unchanged workspace:\n{}\nA failing baseline is expected. Keep the check unchanged and then implement the declared artifacts. No edit was executed.",
            status.pending_baselines.join("\n")
        ));
    }
    repeated_successful_mutation_issue(messages, tc, test_cmd)
}

/// An identical patch/apply_diff call that already succeeded lands the same
/// bytes again — usually as accidental duplication that cannot fix a failing
/// test. A different successful mutation in between can legitimately make the
/// same edit necessary, so only an uninterrupted repeat is blocked.
fn repeated_successful_mutation_issue(
    messages: &[Value],
    tc: &crate::streaming::ToolCallData,
    test_cmd: Option<&str>,
) -> Option<String> {
    if !matches!(tc.name.as_str(), "patch_file" | "apply_diff") {
        return None;
    }
    // Non-idempotent patches legitimately repeat: a replace that keeps its
    // search anchor (e.g. `entry\n# INSERT`) lands again cleanly, and
    // `json_pointer: "/-"` appends are unbounded by design.
    let attempted_args = serde_json::from_str::<Value>(tc.arguments.as_str()).ok()?;
    if tc.name == "patch_file" {
        let search = attempted_args
            .get("search")
            .and_then(Value::as_str)
            .unwrap_or("");
        let replace = attempted_args
            .get("replace")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !search.is_empty() && replace.contains(search) {
            return None;
        }
        if attempted_args
            .get("json_pointer")
            .and_then(Value::as_str)
            .is_some_and(|p| p.ends_with("/-"))
        {
            return None;
        }
    }
    let attempted = super::canonicalize_tool_call_command(tc.name.as_str(), tc.arguments.as_str())
        .unwrap_or_else(|| format!("{}({})", tc.name, tc.arguments));
    let mut pending: std::collections::BTreeMap<String, (String, String)> =
        std::collections::BTreeMap::new();
    let mut prior_success = false;
    for message in crate::task_origin::current_task_messages(messages) {
        match message.get("role").and_then(Value::as_str) {
            Some("assistant") => {
                for call in message
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let id = call.get("id").and_then(Value::as_str).unwrap_or("");
                    let Some(function) = call.get("function") else {
                        continue;
                    };
                    let name = function.get("name").and_then(Value::as_str).unwrap_or("");
                    let arguments = function
                        .get("arguments")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if id.is_empty() {
                        continue;
                    }
                    pending.insert(id.to_string(), (name.to_string(), arguments.to_string()));
                }
            }
            Some("tool") => {
                let Some((name, arguments)) = message
                    .get("tool_call_id")
                    .and_then(Value::as_str)
                    .and_then(|id| pending.remove(id))
                else {
                    continue;
                };
                let content = message.get("content").and_then(Value::as_str).unwrap_or("");
                // Any other landed mutation — including write_file and action
                // execs such as `git checkout` — can restore the exact search
                // text and make a repeat meaningful again.
                let landed_mutation = match name.as_str() {
                    "patch_file" | "apply_diff" => {
                        let trimmed = content.trim_start();
                        trimmed.starts_with("OK: patched '") || trimmed.starts_with("OK: applied ")
                    }
                    "write_file" => content.trim_start().starts_with("OK: wrote '"),
                    "exec" => crate::execution_evidence::exec_succeeded(content)
                        && super::parse_exec_command_from_args(arguments.as_str()).is_some_and(
                            |command| {
                                super::exec_verification::ExecVerificationContext::from_messages(
                                    test_cmd,
                                    crate::task_origin::current_task_messages(messages),
                                )
                                .classify(&command)
                                .kind
                                    == super::ExecKind::Action
                            },
                        ),
                    _ => false,
                };
                if !landed_mutation {
                    continue;
                }
                let same_args = name == tc.name
                    && serde_json::from_str::<Value>(arguments.as_str())
                        .ok()
                        .is_some_and(|prior| prior == attempted_args);
                prior_success = same_args;
            }
            _ => {}
        }
    }
    prior_success.then(|| {
        format!(
            "[Requirement Gate]\nThis exact {} call already succeeded earlier; an identical mutation lands the same bytes again and cannot change the failing check.\nAttempted next action: {}\nRequired now: diagnose the auto-test failure output and make a *different* minimal edit — a different search/replace, hunk, or target. If the current file content no longer matches your assumption, re-read the target once first.",
            tc.name,
            super::compact_one_line(&attempted, 180),
        )
    })
}

/// A path the original task declares as an artifact that has no native edit
/// yet and does not exist in the workspace.
pub(super) fn absent_declared_artifact(
    messages: &[Value],
    test_cmd: Option<&str>,
    path: &str,
    tool_root: Option<&str>,
) -> bool {
    let path = path.trim_start_matches("./");
    let Some(root) = tool_root else {
        return false;
    };
    if path.is_empty()
        || !std::fs::symlink_metadata(std::path::Path::new(root).join(path))
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    {
        return false;
    }
    project(messages, test_cmd)
        .pending_artifact_paths
        .iter()
        .any(|pending| pending.trim_start_matches("./") == path)
}

/// The Coder allowance that an authored-test plan or review can count on. A
/// report-only closeout offers only `done` within one wire attempt, so the Coder
/// could neither edit tests nor resubmit: it counts as none.
pub(super) fn test_review_allowance() -> Option<usize> {
    crate::work_budget::current().map(|current| {
        if current.budget.is_report_closeout() {
            0
        } else {
            current.budget.remaining_for("coder")
        }
    })
}

/// One coverage plan after a test file linked to several requirements has been
/// written in the current task (see `test_closeout::plan`). `changed_path` is
/// the path of the successful file change being reported.
pub(super) struct TestPlan {
    pub(super) text: String,
    pub(super) review_floor: Option<usize>,
}

pub(super) fn test_plan(
    messages: &[Value],
    tool_root: Option<&str>,
    changed_path: &str,
    coder_remaining: Option<usize>,
) -> Option<TestPlan> {
    let messages = crate::task_origin::current_task_messages(messages);
    let contract = parse(crate::task_origin::root_user_text(messages))
        .ok()
        .flatten()?;
    let text = test_closeout::plan(
        &contract,
        messages,
        tool_root,
        changed_path,
        coder_remaining,
    )?;
    let floor = test_closeout::floor(&contract);
    let observer_review = crate::work_budget::current().is_some_and(|context| {
        context.role == "coder"
            && context.budget.can_return_to_observer()
            && context.budget.remaining_for("observer") > floor
            && contract
                .requirements
                .iter()
                .any(|r| !r.explicit_test_cases().is_empty())
    });
    Some(TestPlan {
        text,
        review_floor: observer_review.then_some(floor),
    })
}

/// One review of an authored test against the requirements that link it, before
/// the first completion claim of the current task (see `test_closeout`).
pub(super) fn test_closeout(
    messages: &[Value],
    tool_root: Option<&str>,
    coder_remaining: Option<usize>,
) -> Option<String> {
    let messages = crate::task_origin::current_task_messages(messages);
    let contract = parse(crate::task_origin::root_user_text(messages))
        .ok()
        .flatten()?;
    test_closeout::review(&contract, messages, tool_root, coder_remaining)
}

/// After that review, the first completion claim must carry the requested
/// `Test coverage:` map (see `test_closeout::coverage`).
pub(super) fn test_coverage(
    messages: &[Value],
    tool_root: Option<&str>,
    summary: &str,
    coder_remaining: Option<usize>,
) -> Option<String> {
    let messages = crate::task_origin::current_task_messages(messages);
    let contract = parse(crate::task_origin::root_user_text(messages))
        .ok()
        .flatten()?;
    test_closeout::coverage(&contract, messages, tool_root, summary, coder_remaining)
}

pub(super) fn issue(messages: &[Value], test_cmd: Option<&str>) -> Option<String> {
    let status = project(messages, test_cmd);
    (!status.pending.is_empty()).then(|| format!("[Requirement Gate]\n{}\nRequirements come from the original task, not your plan. Run required failing baselines before editing. Use native file tools for declared artifacts, then execute each exact check after the last edit. A passing old test or a claimed plan criterion cannot replace these receipts.", status.pending.join("\n")))
}

#[cfg(test)]
#[path = "requirement_baseline_tests.rs"]
mod baseline_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn root() -> String {
        format!(
            "Implement selection.\n<task_requirements>\n{}\n</task_requirements>",
            json!({
            "version":1,"requirements":[{"id":"selection","description":"selection is wired and documented",
            "artifacts":[{"path":"src/runner.py","kind":"source"},{"path":"tests/test_runner.py","kind":"test"},{"path":"docs/usage.md","kind":"documentation"}],
            "checks":[{"command":"python3 acceptance.py","baseline_failure":true}]}]})
        )
    }
    fn exchange(messages: &mut Vec<Value>, id: &str, tool: &str, args: Value, output: &str) {
        messages.extend([json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":tool,"arguments":args.to_string()}}]}),json!({"role":"tool","tool_call_id":id,"content":output})]);
    }
    #[test]
    fn pending_document_append_uses_a_current_partial_read_of_its_own_path() {
        let mut messages = vec![json!({"role":"user","content":root()})];
        let path = "docs/usage.md";
        let args = json!({"path":path,"start_line":1,"end_line":2});
        let output = "[docs/usage.md] (1600 lines, 78000 bytes) [range: lines 1-2; partial file]\nOverview\nSetup";
        let view = |messages: &[Value]| {
            serde_json::to_value(project(messages, None)).unwrap()["document_ending"].clone()
        };
        for (name, read_args, body) in [
            ("forged", args.clone(), "GOVERNOR BLOCKED"),
            (
                "wrong",
                json!({"path":"docs/other.md","start_line":1,"end_line":2}),
                output,
            ),
        ] {
            exchange(&mut messages, name, "read_file", read_args, body);
            assert!(view(&messages).is_null());
        }
        exchange(&mut messages, "observed", "read_file", args, output);
        assert_eq!(
            view(&messages),
            json!({"read_call_id":"observed","read_file":{"path":path,"start_line":1589,"end_line":1600}})
        );
        let mut stale = messages.clone();
        exchange(
            &mut stale,
            "change",
            "exec",
            json!({"command":"python3 modify.py"}),
            "OK (exit_code: 0)",
        );
        assert!(view(&stale).is_null());
        exchange(
            &mut messages,
            "tail",
            "read_file",
            json!({"path":path,"start_line":1589,"end_line":1600}),
            "[docs/usage.md] (1600 lines, 78000 bytes) [range: lines 1589-1600; partial file]\nend",
        );
        assert!(view(&messages).is_null());
        exchange(
            &mut messages,
            "applied",
            "patch_file",
            json!({"path":path}),
            "OK: patched 'docs/usage.md'",
        );
        assert!(view(&messages).is_null());
    }

    #[test]
    fn old_test_pass_and_self_declared_plan_cannot_complete_missing_artifacts() {
        let mut messages = vec![json!({"role":"user","content":root()})];
        exchange(
            &mut messages,
            "old",
            "exec",
            json!({"command":"python3 old_tests.py"}),
            "OK (exit_code: 0)",
        );
        exchange(
            &mut messages,
            "partial",
            "patch_file",
            json!({"path":"src/runner.py"}),
            "OK: patched 'src/runner.py'",
        );
        exchange(
            &mut messages,
            "check",
            "exec",
            json!({"command":"python3 acceptance.py"}),
            "OK (exit_code: 0)",
        );
        let issue = issue(&messages, None).unwrap();
        assert_eq!(
            serde_json::to_value(project(&messages, None)).unwrap()["pending_artifact_paths"],
            json!(["tests/test_runner.py", "docs/usage.md"])
        );
        assert!(issue.contains("tests/test_runner.py"));
        assert!(issue.contains("docs/usage.md"));
        assert!(issue.contains("failing baseline"));
        let mut outcome = super::super::outcome::TaskOutcome::default();
        outcome.accept_done(&[]);
        assert!(!outcome.completed(&messages));
    }

    #[test]
    fn editing_cannot_destroy_an_unrecorded_baseline() {
        let mut messages = vec![json!({"role":"user","content":root()})];
        let mut call = crate::streaming::ToolCallData {
            id: "edit".into(),
            name: "patch_file".into(),
            thought_signature: None,
            arguments: json!({"path":"src/runner.py","search":"old","replace":"new"}).to_string(),
        };
        let harness = super::super::task_harness::TaskHarness::infer(&root(), false);
        let blocked = super::super::task_harness::build_progress_gate_block(
            harness, &call, &messages, None, None, None, 0,
        )
        .unwrap();
        assert!(blocked.contains("Before editing"));
        call.name = "exec".into();
        call.arguments = json!({"command":"python3 acceptance.py"}).to_string();
        assert!(is_pending_baseline(&call, &messages, None));
        assert!(mutation_issue(&call, &messages, None).is_none());
        exchange(
            &mut messages,
            "red",
            "exec",
            json!({"command":"python3 acceptance.py"}),
            "FAILED (exit_code: 1)",
        );
        assert!(!is_pending_baseline(&call, &messages, None));
        call.name = "patch_file".into();
        assert!(mutation_issue(&call, &messages, None).is_none());
    }
    #[test]
    fn red_then_edits_then_green_survives_resume_and_invalidates_after_another_edit_or_failed_rerun(
    ) {
        let mut messages = vec![json!({"role":"user","content":root()})];
        exchange(
            &mut messages,
            "baseline",
            "exec",
            json!({"command":"python3 acceptance.py"}),
            "FAILED (exit_code: 1)",
        );
        for (id, path) in [
            ("s", "src/runner.py"),
            ("t", "tests/test_runner.py"),
            ("d", "docs/usage.md"),
        ] {
            exchange(
                &mut messages,
                id,
                "patch_file",
                json!({"path":path}),
                &format!("OK: patched '{path}'"),
            );
        }
        exchange(
            &mut messages,
            "green",
            "exec",
            json!({"command":"python3 acceptance.py"}),
            "OK (exit_code: 0)",
        );
        assert!(issue(&messages, None).is_none());
        messages = serde_json::from_str(&serde_json::to_string(&messages).unwrap()).unwrap();
        for index in 0..60 {
            exchange(
                &mut messages,
                &format!("pwd-{index}"),
                "exec",
                json!({"command":"pwd"}),
                "OK (exit_code: 0)\n/workspace",
            );
        }
        super::super::message_window::prune_message_window(&mut messages);
        assert!(
            messages.len() < 100,
            "old inspection commands should be pruned"
        );
        assert!(
            issue(&messages, None).is_none(),
            "keep baseline, edits and green proof"
        );
        messages.push(crate::task_origin::user_message(
            "Continue.",
            crate::task_origin::MessageOrigin::Runtime,
        ));
        assert!(issue(&messages, None).is_none());
        exchange(
            &mut messages,
            "again",
            "patch_file",
            json!({"path":"src/runner.py"}),
            "OK: patched 'src/runner.py'",
        );
        assert!(issue(&messages, None)
            .unwrap()
            .contains("current successful check"));
        exchange(
            &mut messages,
            "green2",
            "exec",
            json!({"command":"python3 acceptance.py"}),
            "OK (exit_code: 0)",
        );
        exchange(
            &mut messages,
            "red",
            "exec",
            json!({"command":"python3 acceptance.py"}),
            "FAILED (exit_code: 1)",
        );
        assert!(issue(&messages, None).is_some());
        messages.push(json!({"role":"user","content":"Explain a different task"}));
        assert!(!project(&messages, None).declared);
    }
    #[test]
    fn malformed_contract_fails_closed_and_examples_or_model_text_cannot_add_requirements() {
        assert!(parse("<task_requirements>\n{}").is_err());
        assert!(parse(&format!("```text\n{}\n```", root()))
            .unwrap()
            .is_none());
        let messages = vec![
            json!({"role":"user","content":"Explain"}),
            json!({"role":"assistant","content":root()}),
        ];
        assert!(!project(&messages, None).declared);
    }
}

#[cfg(test)]
mod delivery_tests {
    use super::*;

    #[test]
    fn pending_artifacts_require_rechecking_even_previously_passing_commands() {
        let mut status = Status {
            declared: true,
            pending_artifact_paths: vec!["guide.md".into()],
            ..Default::default()
        };
        let checks = vec!["visible".into(), "stock".into(), "stock".into()];
        let pending = vec!["stock".into()];
        assert_eq!(
            status
                .delivery_floor(&checks, &pending)
                .unwrap()
                .minimum_coder_requests,
            4
        );
        status.pending_artifact_paths.clear();
        assert_eq!(
            status
                .delivery_floor(&checks, &pending)
                .unwrap()
                .minimum_coder_requests,
            2
        );
        assert!(Status::default()
            .delivery_floor(&checks, &pending)
            .is_none());
    }
}

#[cfg(test)]
mod repeated_mutation_tests {
    use super::*;
    use serde_json::json;

    fn exchange(messages: &mut Vec<Value>, id: &str, tool: &str, args: Value, output: &str) {
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":tool,"arguments":args.to_string()}}]}),
            json!({"role":"tool","tool_call_id":id,"content":output}),
        ]);
    }

    fn patch_args() -> Value {
        json!({"path":"src/lib.rs","search":"old guard","replace":"new guard"})
    }

    fn attempt() -> crate::streaming::ToolCallData {
        crate::streaming::ToolCallData {
            id: "next".into(),
            name: "patch_file".into(),
            arguments: patch_args().to_string(),
            thought_signature: None,
        }
    }

    #[test]
    fn identical_successful_patch_repeat_is_blocked_until_another_edit_lands() {
        let mut messages = vec![json!({"role":"user","content":"Fix it."})];
        assert!(mutation_issue(&attempt(), &messages, None).is_none());
        exchange(
            &mut messages,
            "p1",
            "patch_file",
            patch_args(),
            "OK: patched 'src/lib.rs' (+1 lines)",
        );
        let issue = mutation_issue(&attempt(), &messages, None)
            .expect("uninterrupted identical success must be blocked");
        assert!(issue.contains("already succeeded"), "{issue}");
        // A failed retry does not reset the record; a different landed edit does.
        exchange(
            &mut messages,
            "p2",
            "patch_file",
            patch_args(),
            "GOVERNOR BLOCKED",
        );
        assert!(mutation_issue(&attempt(), &messages, None).is_some());
        exchange(
            &mut messages,
            "p3",
            "patch_file",
            json!({"path":"src/lib.rs","search":"other","replace":"else"}),
            "OK: patched 'src/lib.rs' (+1 lines)",
        );
        assert!(
            mutation_issue(&attempt(), &messages, None).is_none(),
            "an intervening different edit can restore the search text"
        );
    }

    #[test]
    fn failed_or_unchanged_patches_do_not_arm_the_repeat_gate() {
        let mut messages = vec![json!({"role":"user","content":"Fix it."})];
        exchange(
            &mut messages,
            "p1",
            "patch_file",
            patch_args(),
            "ERROR: search string not found",
        );
        assert!(mutation_issue(&attempt(), &messages, None).is_none());
        exchange(
            &mut messages,
            "p2",
            "apply_diff",
            json!({"path":"src/lib.rs","diff":"@@ -1 +1 @@\n-old\n+new"}),
            "OK: applied 1/1 hunk(s) to 'src/lib.rs'",
        );
        assert!(
            mutation_issue(&attempt(), &messages, None).is_none(),
            "a different tool signature is a different mutation"
        );
    }
}

#[cfg(test)]
mod repeat_gate_hardening_tests {
    use super::*;
    use serde_json::json;

    fn exchange(messages: &mut Vec<Value>, id: &str, tool: &str, args: Value, output: &str) {
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":tool,"arguments":args.to_string()}}]}),
            json!({"role":"tool","tool_call_id":id,"content":output}),
        ]);
    }

    #[test]
    fn anchor_retaining_and_append_patches_may_repeat() {
        let mut messages = vec![json!({"role":"user","content":"Fix it."})];
        let anchor = json!({"path":"src/lib.rs","search":"# INSERT","replace":"entry\n# INSERT"});
        exchange(
            &mut messages,
            "p1",
            "patch_file",
            anchor.clone(),
            "OK: patched 'src/lib.rs' (+1 lines)",
        );
        let call = crate::streaming::ToolCallData {
            id: "n".into(),
            name: "patch_file".into(),
            arguments: anchor.to_string(),
            thought_signature: None,
        };
        assert!(mutation_issue(&call, &messages, None).is_none());
        let append = crate::streaming::ToolCallData {
            arguments: json!({"path":"data.json","json_pointer":"/values/-","json_value":"0"})
                .to_string(),
            ..call
        };
        assert!(mutation_issue(&append, &messages, None).is_none());
    }

    #[test]
    fn write_file_success_resets_the_repeat_gate() {
        let mut messages = vec![json!({"role":"user","content":"Fix it."})];
        let args = json!({"path":"src/lib.rs","search":"old","replace":"new"});
        exchange(
            &mut messages,
            "p1",
            "patch_file",
            args.clone(),
            "OK: patched 'src/lib.rs' (+1 lines)",
        );
        exchange(
            &mut messages,
            "w1",
            "write_file",
            json!({"path":"src/lib.rs","content":"old"}),
            "OK: wrote 'src/lib.rs'",
        );
        let call = crate::streaming::ToolCallData {
            id: "n".into(),
            name: "patch_file".into(),
            arguments: args.to_string(),
            thought_signature: None,
        };
        assert!(mutation_issue(&call, &messages, None).is_none());
    }
}
