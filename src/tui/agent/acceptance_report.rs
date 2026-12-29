//! Lossless handoff for authored completion: stable criterion references plus
//! currently citable native receipts. Never guess which criterion a check proves.
use super::*;
use anyhow::Context;

#[cfg(test)]
#[path = "acceptance_report/check_reference_tests.rs"]
mod check_reference_tests;

pub(super) struct CurrentEvidence {
    pub commands: Vec<String>,
    pub citable_checks: Vec<check_catalog::Check>,
}

impl CurrentEvidence {
    pub(super) fn from_native(
        messages: &[serde_json::Value],
        test_cmd: Option<&str>,
        tool_root: Option<&str>,
    ) -> Self {
        let packet = evidence_packet::project(messages, test_cmd);
        Self::from_packet(messages, test_cmd, tool_root, &packet)
    }

    pub(super) fn from_packet(
        messages: &[serde_json::Value],
        test_cmd: Option<&str>,
        tool_root: Option<&str>,
        packet: &evidence_packet::ExecutionPacket,
    ) -> Self {
        Self {
            commands: current_commands_in_packet(messages, test_cmd, packet),
            citable_checks: citable_checks(
                crate::task_origin::root_user_text(messages),
                tool_root,
                packet,
            ),
        }
    }
}

/// A declared ID requires the exact command's latest execution to be a
/// current success at tool_root. Older receipts may store a lexical cwd
/// alias, so a later execution elsewhere cannot leave the ID citable.
fn citable_checks(
    root: &str,
    tool_root: Option<&str>,
    packet: &evidence_packet::ExecutionPacket,
) -> Vec<check_catalog::Check> {
    use std::path::Path;
    let Some(root_path) = tool_root.map(Path::new).filter(|p| p.is_absolute()) else {
        return Vec::new();
    };
    check_catalog::Catalog::from_root(root)
        .checks
        .into_iter()
        .filter(|check| {
            packet
                .actions
                .iter()
                .filter(|a| {
                    a.tool == "exec"
                        && a.executed == Some(true)
                        && a.arguments["command"] == check.command
                })
                .max_by_key(|a| a.result_step)
                .is_some_and(|a| {
                    a.succeeded == Some(true)
                        && a.freshness == current_evidence::Freshness::Current
                        && a.exec_cwd
                            .as_deref()
                            .is_some_and(|cwd| Path::new(cwd) == root_path)
                })
        })
        .collect()
}

/// An explicit @check-id selects the original successful command. The authored
/// criterion mapping and provider arguments remain intact.
pub(super) fn resolve_evidence(
    value: &serde_json::Value,
    evidence: &CurrentEvidence,
) -> Result<Vec<DoneAcceptanceEvidence>> {
    let mut rows = parse_done_acceptance_evidence(value);
    for row in &mut rows {
        // A real command beginning with @ keeps its existing literal meaning.
        if evidence.commands.contains(&row.command) {
            continue;
        }
        if let Some(id) = row.command.strip_prefix('@') {
            let check = evidence.citable_checks.iter().find(|check| check.id == id).with_context(|| {
                format!("Acceptance check reference @{id} has no current successful receipt at tool_root in this task")
            })?;
            row.command.clone_from(&check.command);
        }
    }
    Ok(rows)
}

/// Parse `done.acceptance_evidence` rows. Object rows
/// (`{"criterion": ..., "command": ...}`) are the canonical contract; flat
/// string rows (`"<criterion> | <command>"`) are accepted for providers whose
/// tool-call layer is advertised the flattened schema (e.g. Gemini's
/// OpenAI-compatible endpoint, which can otherwise drop nested calls as
/// MALFORMED_FUNCTION_CALL).
pub(super) fn parse_done_acceptance_evidence(
    value: &serde_json::Value,
) -> Vec<DoneAcceptanceEvidence> {
    let serde_json::Value::Array(items) = value else {
        return Vec::new();
    };

    items
        .iter()
        .filter_map(|item| {
            if let serde_json::Value::Object(map) = item {
                let criterion = map
                    .get("criterion")
                    .and_then(|v| v.as_str())
                    .map(|v| compact_one_line(v.trim(), 160))
                    .filter(|v| !v.is_empty())?;
                let command = map
                    .get("command")
                    .and_then(|v| v.as_str())
                    .map(|v| v.trim().to_owned())
                    .filter(|v| !v.is_empty())?;
                return Some(DoneAcceptanceEvidence { criterion, command });
            }
            if let serde_json::Value::String(row) = item {
                let (criterion, command) = row.split_once('|')?;
                let criterion = criterion.trim();
                let command = command.trim();
                if criterion.is_empty() || command.is_empty() {
                    return None;
                }
                return Some(DoneAcceptanceEvidence {
                    criterion: compact_one_line(criterion, 160),
                    command: command.to_owned(),
                });
            }
            None
        })
        .collect()
}

pub(super) fn criteria(plan: Option<&PlanBlock>) -> Vec<serde_json::Value> {
    plan.into_iter().flat_map(|plan| plan.acceptance_criteria.iter().enumerate()
        .map(|(idx, criterion)| json!({"reference":format!("acceptance {}", idx + 1),"criterion":criterion})))
        .collect()
}

#[cfg(test)]
pub(super) fn current_commands(
    messages: &[serde_json::Value],
    test_cmd: Option<&str>,
) -> Vec<String> {
    let evidence = evidence_packet::project(messages, test_cmd);
    current_commands_in_packet(messages, test_cmd, &evidence)
}

fn current_commands_in_packet(
    messages: &[serde_json::Value],
    test_cmd: Option<&str>,
    evidence: &evidence_packet::ExecutionPacket,
) -> Vec<String> {
    let messages = crate::task_origin::current_task_messages(messages);
    let mut commands = Vec::new();
    for action in evidence.current_actions() {
        // Terminal narration is never independent proof of an acceptance item,
        // including an honest blocked report retained across continuation.
        if action.tool == "done" {
            continue;
        }
        let result = action.result.as_deref().unwrap_or("");
        let command = if action.tool == "exec" && action.succeeded == Some(true) {
            action.arguments["command"].as_str().map(str::to_owned)
        } else if action.tool != "exec"
            && action.executed == Some(true)
            && non_exec_tool_succeeded(result)
        {
            canonicalize_tool_call_command(&action.tool, &action.arguments.to_string())
        } else {
            None
        };
        if let Some(command) = command.filter(|c| !c.is_empty()) {
            if !commands.contains(&command) {
                commands.push(command);
            }
        }
    }
    // Automatic tests are separate receipts and retain their configured command;
    // accept them only if the existing proof restorer still considers them fresh.
    let (_, mutation, build, behavioral, _) = restore_done_gate_from_messages(messages, test_cmd);
    if build
        .max(behavioral)
        .is_some_and(|step| step >= mutation.unwrap_or(0))
    {
        if let Some(command) = test_cmd {
            let fresh_auto = evidence.current_actions().iter().any(|action| {
                action
                    .result_step
                    .is_some_and(|step| step >= mutation.unwrap_or(0))
                    && messages.iter().any(|message| {
                        message["role"] == "tool"
                            && message["tool_call_id"] == action.call_id
                            && crate::execution_evidence::auto_test_succeeded(
                                &action.tool,
                                message["content"].as_str().unwrap_or(""),
                            )
                    })
            });
            if fresh_auto && !commands.iter().any(|known| known == command) {
                commands.push(command.to_string());
            }
        }
    }
    commands
}

/// Keep the reporting vocabulary in sync with the current receipts. Even
/// an example in a tool description can look like an available check ID.
pub(super) fn guidance(checks: &[check_catalog::Check]) -> String {
    let ids = if checks.is_empty() {
        "No check ID is currently citable. An earlier pass can be described in the summary."
    } else {
        "Only IDs listed in citable_checks may abbreviate a successful command as @<id>."
    };
    format!("Assign each criterion exactly once across completed_acceptance and remaining_acceptance. Supply one acceptance_evidence row per completed criterion using a current command verbatim. {ids} Keep unverified criteria remaining. If all remain, return completed_acceptance=[] and acceptance_evidence=[].")
}

pub(super) fn hint(plan: Option<&PlanBlock>, evidence: &CurrentEvidence) -> String {
    format!("\n[Authored acceptance mapping]\n{} If one criterion needs multiple checks, describe them in summary and cite the decisive recorded check. All required exact checks remain independently enforced. Repair this report using retained proof. Do not rerun passed checks just to repair its format.\n{}\n",
        guidance(&evidence.citable_checks),
        json!({"criteria":criteria(plan),"current_commands":evidence.commands,"citable_checks":evidence.citable_checks}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn exchange(
        messages: &mut Vec<serde_json::Value>,
        id: &str,
        name: &str,
        args: serde_json::Value,
        output: &str,
    ) {
        messages.extend([json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":name,"arguments":args.to_string()}}]}), json!({"role":"tool","tool_call_id":id,"content":output})]);
    }
    #[test]
    fn reporting_commands_exclude_old_reads_failed_reruns_and_previous_tasks() {
        let mut messages = vec![json!({"role":"user","content":"Repair files and verify"})];
        exchange(
            &mut messages,
            "old",
            "read_file",
            json!({"path":"receipt.txt"}),
            "[receipt.txt] (1 lines, 5 bytes)\nstale",
        );
        exchange(
            &mut messages,
            "edit",
            "patch_file",
            json!({"path":"source.txt","search":"old","replace":"new"}),
            "OK: patched 'source.txt'",
        );
        exchange(
            &mut messages,
            "pass",
            "exec",
            json!({"command":"cargo test"}),
            "OK (exit_code: 0)",
        );
        exchange(
            &mut messages,
            "fail",
            "exec",
            json!({"command":"cargo test"}),
            "FAILED (exit_code: 1)",
        );
        let commands = current_commands(&messages, None);
        assert!(!commands
            .iter()
            .any(|c| c.contains("receipt.txt") || c == "cargo test"));
        exchange(
            &mut messages,
            "fresh",
            "exec",
            json!({"command":"cargo test"}),
            "OK (exit_code: 0)",
        );
        assert!(current_commands(&messages, None).contains(&"cargo test".into()));
        messages.push(json!({"role":"user","content":"Different task"}));
        assert!(current_commands(&messages, None).is_empty());
    }
    #[test]
    fn exact_commands_survive_parsing_without_truncation() {
        let command = format!(
            "grep -q '{}' file.json && printf done > receipt.txt",
            "A".repeat(250)
        );
        let rows = parse_done_acceptance_evidence(
            &json!([{"criterion":"acceptance 1","command":command}]),
        );
        assert_eq!(rows[0].command, command);
    }

    #[test]
    fn string_row_evidence_parses_criterion_and_command() {
        let rows = parse_done_acceptance_evidence(&json!([
            "acceptance 1 | grep -q \"src/lib.rs\" spec.json",
            {"criterion": "acceptance 2", "command": "cargo test"},
            "missing-separator",
            " | no-criterion",
            "no-command | ",
        ]));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].criterion, "acceptance 1");
        assert_eq!(rows[0].command, "grep -q \"src/lib.rs\" spec.json");
        assert_eq!(rows[1].criterion, "acceptance 2");
        assert_eq!(rows[1].command, "cargo test");
    }

    #[test]
    fn shell_proof_cannot_be_shortened_or_case_folded_to_another_command() {
        let plan = PlanBlock {
            goal: "Report proof".into(),
            steps: vec!["Verify".into(), "Report".into()],
            acceptance_criteria: vec!["Receipt is current".into()],
            risks: "stale proof".into(),
            assumptions: "native evidence".into(),
        };
        let command = "grep -q 'Case' spec.json && printf current > receipt.txt";
        for candidate in [
            "grep -q 'Case' spec.json",
            "grep -q 'case' spec.json && printf current > receipt.txt",
            command,
        ] {
            let result = validate_done_acceptance(
                Some(&plan),
                &["acceptance 1".into()],
                &[],
                &[DoneAcceptanceEvidence {
                    criterion: "acceptance 1".into(),
                    command: candidate.into(),
                }],
                &[command.into()],
                &ObservationEvidence::default(),
            );
            assert_eq!(result.is_ok(), candidate == command, "{candidate}");
        }
    }
}
