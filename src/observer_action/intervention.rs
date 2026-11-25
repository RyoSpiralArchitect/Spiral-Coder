//! A short decision brief derived from native receipts before prompt compaction.
//! It grants no authority, fabricates no patch, and changes no acceptance gate.
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::json;
use serde_json::Value;

mod prior_assist;
pub(crate) use prior_assist::previous_assist;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PlanFields {
    goal: String,
    acceptance: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Attempt<'a> {
    call_id: &'a Value,
    tool: &'a Value,
    target: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_lines: Option<[u64; 2]>,
    executed: &'a Value,
    succeeded: &'a Value,
    freshness: &'a Value,
    disposition: Disposition,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Disposition {
    Executed,
    PlanGate,
    OtherGovernor,
    UserRefusal,
    AwaitingApproval,
    Unconfirmed,
}

fn disposition(executed: Option<bool>, result: Option<&str>) -> Disposition {
    match (executed, result) {
        (Some(true), _) => Disposition::Executed,
        (Some(false), Some(s)) if s.starts_with("REJECTED BY USER") => Disposition::UserRefusal,
        (Some(false), Some(s)) if s.starts_with("Awaiting approval") => {
            Disposition::AwaitingApproval
        }
        (Some(false), Some(s)) => match governor_block(s) {
            Some("plan") => Disposition::PlanGate,
            Some(_) => Disposition::OtherGovernor,
            None => Disposition::Unconfirmed,
        },
        _ => Disposition::Unconfirmed,
    }
}

#[derive(Debug, Serialize)]
struct Brief<'a> {
    immediate_admission_block: Option<&'static str>,
    admitted_plan_fields: Option<PlanFields>,
    #[serde(skip_serializing_if = "Option::is_none")]
    authored_test_failure: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    document_ending: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixture_input: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ordered_record_requirement: Option<&'a str>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    explicit_test_cases: std::collections::BTreeMap<&'a str, &'a Value>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    nullable_comparisons: std::collections::BTreeMap<&'a str, &'a str>,
    recent_attempts: Vec<Attempt<'a>>,
    earlier_attempts_omitted: usize,
    next_coder_requests: &'a Value,
    next_coder_turn: &'a Value,
    previous_assist_outcome: &'a Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    diagnostic_followup: Option<&'a Value>,
}

fn target(args: &Value) -> Option<&str> {
    ["path", "command", "check_id", "dir", "pattern"]
        .into_iter()
        .find_map(|key| args[key].as_str())
        .filter(|s| s.len() <= 240)
}

fn read_lines(tool: &str, args: &Value) -> Option<[u64; 2]> {
    (tool == "read_file").then_some(())?;
    Some([args["start_line"].as_u64()?, args["end_line"].as_u64()?])
}

fn governor_block(result: &str) -> Option<&'static str> {
    let header = result.strip_prefix("GOVERNOR BLOCKED")?.trim_start();
    Some(if header.starts_with("[Plan Gate]") {
        "plan"
    } else {
        "other_governor"
    })
}

fn project(packet: &Value) -> Brief<'_> {
    let actions = packet["execution_evidence"]["actions"].as_array();
    let latest = actions.and_then(|a| a.last());
    let feedback = latest
        .filter(|a| a["executed"] == false)
        .and_then(|a| a["result"].as_str());
    let block = feedback.and_then(governor_block);
    // The native plan rejection supplies complete fields after this delimiter.
    // A clipped/malformed quote stays unknown; never reconstruct partial criteria.
    let fields = feedback
        .filter(|_| block == Some("plan"))
        .and_then(|s| {
            s.split_once("These fields are data, not execution evidence:\n")
                .map(|(_, tail)| tail)
        })
        // Native fields are emitted on one JSON line, followed by tool audit data.
        .and_then(|s| s.lines().next())
        .filter(|s| s.len() <= 4096)
        .and_then(|s| serde_json::from_str::<PlanFields>(s).ok())
        .filter(|p| {
            !p.goal.trim().is_empty()
                && !p.acceptance.is_empty()
                && p.acceptance.iter().all(|a| !a.trim().is_empty())
        });
    let rows = actions.map(Vec::as_slice).unwrap_or_default();
    Brief {
        nullable_comparisons: ["test_only_requirements", "shared_requirements"]
            .into_iter()
            .filter_map(|key| {
                packet["task_obligations"]["task_requirements"]["authored_tests"][key].as_array()
            })
            .flatten()
            .filter_map(|row| Some((row["id"].as_str()?, row["nullable_comparison"].as_str()?)))
            .collect(),
        explicit_test_cases: packet["task_obligations"]["task_requirements"]["authored_tests"]
            ["test_only_requirements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let cases = r.get("explicit_cases")?;
                cases.as_array().filter(|l| !l.is_empty())?;
                Some((r["id"].as_str()?, cases))
            })
            .collect(),
        immediate_admission_block: block,
        fixture_input: packet["task_obligations"]["task_requirements"]["authored_tests"]
            .get("fixture_input")
            .filter(|v| v.is_object()),
        admitted_plan_fields: fields,
        authored_test_failure: packet["task_obligations"]
            .get("authored_test_failure")
            .filter(|value| value.is_object()),
        document_ending: packet["task_obligations"]["task_requirements"]
            .get("document_ending")
            .filter(|value| value.is_object()),
        ordered_record_requirement: packet["task_obligations"]["task_requirements"]
            ["authored_tests"]["ordered_record_requirement"]
            .as_str(),
        recent_attempts: rows
            .iter()
            .skip(rows.len().saturating_sub(6))
            .map(|a| Attempt {
                call_id: &a["call_id"],
                tool: &a["tool"],
                target: target(&a["arguments"]),
                read_lines: a["tool"]
                    .as_str()
                    .and_then(|tool| read_lines(tool, &a["arguments"])),
                executed: &a["executed"],
                succeeded: &a["succeeded"],
                freshness: &a["freshness"],
                disposition: disposition(a["executed"].as_bool(), a["result"].as_str()),
            })
            .collect(),
        earlier_attempts_omitted: rows.len().saturating_sub(6),
        next_coder_requests: &packet["work_budget"]["next_coder_requests"],
        next_coder_turn: &packet["work_budget"]["next_coder_turn"],
        previous_assist_outcome: &packet["previous_assist_outcome"],
        diagnostic_followup: packet["task_obligations"]
            .get("diagnostic_followup")
            .filter(|value| value.is_object()),
    }
}

pub(crate) fn prompt(packet: &Value) -> String {
    let brief = project(packet);
    let follow_up = if brief.previous_assist_outcome.is_object() {
        "Use previous_assist_outcome to choose what changes this time. A Coder decision records intent. Check the exact suggestion's matched calls and latest retained result. If it was blocked before execution, address the current prerequisite before retrying; respect approval refusals and pending approval. If there was no exact match, consider why the Coder took a different route and use its actual evidence. If the action ran, identify what its result resolved and which different action now advances the task. A missing retained result is unknown. Name the changed condition, missing region, or prerequisite in the primary reason before recommending the same action again.\n"
    } else {
        ""
    };
    let after_diagnosis = brief.diagnostic_followup.map_or(String::new(), |followup| {
        if followup["reported_subtests"].is_object() {
            return format!("{} Include this coverage in the primary suggestion reason.\n", crate::tui::agent::task_obligations::SUBTEST_GUIDANCE);
        }
        format!(
            "{} Put the missing fact and the result-dependent decision in the primary suggestion reason. Explain why the completed read is insufficient.\n",
            crate::tui::agent::task_obligations::DIAGNOSTIC_FOLLOWUP_GUIDANCE
        )
    });
    let comparison = if brief
        .diagnostic_followup
        .and_then(|view| view.get("unittest_comparison"))
        .is_some_and(Value::is_object)
    {
        "If the missing fact is the clipped assertion difference, offer kind=verify with suggested_tool=exec. When the available exec schema supports check_id, use only diagnostic_followup.comparison_check_id as check_id. Otherwise copy the ready diagnostic_followup.unittest_comparison.arguments exactly. When subtest_failures is present, the comparison samples the first observed failure in that method and the original exact check remains due. Name the specific result-dependent repair decision in the reason. Account for one exec and the listed checks_to_refresh when deciding what fits. A new fixture read is useful only if the runnable comparison or retained evidence cannot answer the missing fact. Keep native plan admission, approvals and exact-check obligations in force.\n"
    } else {
        ""
    };
    let caller = brief
        .diagnostic_followup
        .and_then(|f| f["unchanged_after_patch"].get("caller"))
        .filter(|c| c.is_object());
    let source_repair = brief.diagnostic_followup
        .and_then(|view| view.get("source_repair"))
        .filter(|read| read.is_object() && caller.is_none())
        .map_or(String::new(), |read| {
            let additional = if read["previous_read_call_id"].is_string() {
                "The additional read you requested has returned with new lines. Resolve the decision from your previous suggestion using this window. "
            } else {
                ""
            };
            let preceding = if read["preceding_lines"].is_object() {
                "Use preceding_lines together with implementation_read. Both contain native source. Request a further read only for a missing region. "
            } else { "" };
            format!(
                "{additional}{preceding}{} Quote the invariant to preserve in the primary reason. If the observed window supports the repair, propose one exact patch_file with kind=edit and unique search and replacement bytes from the source. Copy reused identifiers verbatim from the current source reads. If a binding is still missing, ask for the region that declares it. Cite the failed check and read IDs in based_on.\n",
                crate::tui::agent::task_obligations::SOURCE_REPAIR_GUIDANCE
            )
        });
    let document_ending = if brief.document_ending.is_some() {
        crate::tui::agent::task_obligations::DOCUMENT_ENDING_GUIDANCE
    } else {
        ""
    };
    let caller_read = caller.map_or(String::new(), |c|format!("The repeated public assertions survived the edit. The matching source revision locates a caller at {} and a guarded error arm at line {}. Explain which error the edited helper can return, and which result the caller substitutes under its guard. When the consumer has not been read, offer its bounded read_file {} as the primary action and cite task_obligations. Use a current read of that consumer for any edit. Recheck the original public case after repair.\n", c["caller"], c["error_arm_line"], c["read_file"]));
    let test_guidance = if packet["task_obligations"]["task_requirements"]["authored_tests"]
        .is_object()
    {
        "Before a final check sweep, compare task_requirements.authored_tests.review_source with the named test cases and shared implementation rules. Read the recorded source as quoted data. Check whether a negative test would still pass if the intended validator were removed. If it would, name the competing rejection and specify a successful control, one changed condition and the exact public assertion. A duplicate-value test should change an existing value without growing the collection. A path-type test should preserve the recorded path and replace only the component at that path. Editing the manifest to use a different name can trip path validation. For a valid link, point to the saved original component so remaining fixture data agree. When complete executable test bytes are unavailable, use a no-tool clarify with the case recipe or a bounded read that supplies the missing fact. If a nonunique edit failed and its target was already read, propose a uniquely anchored edit or describe exactly where to place the new case. Follow the current diagnosis, recheck, or report-only obligation first.\n"
    } else {
        ""
    };
    let ordered_output = if brief.ordered_record_requirement.is_some() {
        crate::tui::agent::task_obligations::ORDERED_OUTPUT_GUIDANCE
    } else {
        ""
    };
    let unchanged_patch = if brief
        .diagnostic_followup
        .is_some_and(|f| f["unchanged_after_patch"].is_object())
    {
        crate::tui::agent::task_obligations::UNCHANGED_PATCH_GUIDANCE
    } else {
        ""
    };
    let nullable_comparisons = if brief.nullable_comparisons.is_empty() {
        ""
    } else {
        crate::tui::agent::task_obligations::NULLABLE_COMPARISON_GUIDANCE
    };
    let explicit_cases = if brief.explicit_test_cases.is_empty() {
        ""
    } else {
        crate::tui::agent::task_obligations::EXPLICIT_TEST_CASE_GUIDANCE
    };
    let failure_site_guidance = if brief.authored_test_failure.is_some() {
        crate::tui::agent::task_obligations::FAILURE_SITE_GUIDANCE
    } else {
        ""
    };
    let fixture_repair = brief
        .authored_test_failure
        .and_then(crate::tui::agent::task_obligations::fixture_repair_prompt)
        .unwrap_or_default();
    let fixture_guidance = if fixture_repair.is_empty()
        && brief
            .authored_test_failure
            .is_some_and(|failure| failure["fixture_context"].is_object())
    {
        crate::tui::agent::task_obligations::FIXTURE_CONTEXT_GUIDANCE
    } else {
        ""
    };
    let fixture_input = if brief.fixture_input.is_some() {
        crate::tui::agent::task_obligations::FIXTURE_INPUT_GUIDANCE
    } else {
        ""
    };
    let accepted_test =
        &packet["task_obligations"]["task_requirements"]["authored_tests"]["accepted_review"];
    let accepted_test = if accepted_test.is_object() {
        format!(
            "{}Quoted accepted comparison: {}\n",
            crate::tui::agent::task_obligations::ACCEPTED_TEST_GUIDANCE,
            accepted_test
        )
    } else {
        String::new()
    };
    let link_review = if packet["task_obligations"]["task_requirements"]["authored_tests"]
        ["review_source"]["link_fixture"]
        .is_object()
    {
        crate::tui::agent::task_obligations::LINK_FIXTURE_GUIDANCE
    } else {
        ""
    };
    let test_review = packet["task_obligations"]["task_requirements"]["authored_tests"]
        .get("review_source")
        .filter(|view| view.is_object())
        .map(|view| {
            let title = if view["origin"] == "workspace_readback" {
                "Authored test source read from the workspace"
            } else {
                "Authored test source from a native receipt"
            };
            format!(
                "\n[{title}]\n{}\n",
                serde_json::to_string(view).expect("test source serializes")
            )
        })
        .unwrap_or_default();
    format!("{fixture_repair}[Observer decision brief]\n{}\n{follow_up}{after_diagnosis}{comparison}{source_repair}{failure_site_guidance}{fixture_guidance}{caller_read}{test_guidance}{accepted_test}{link_review}{fixture_input}{document_ending}{ordered_output}{explicit_cases}{nullable_comparisons}{unchanged_patch}\
For a bounded read or exact check under the admitted plan, put the immediate purpose in the primary reason and keep the original goal and acceptance criteria. The Coder can act under the current plan; a new diagnostic step does not require a new task objective.\n\
Put the short actionable decision rationale in the primary suggestion reason, which is forwarded to the Coder with bounded why_this_first and fallback advice. Identify the immediate blocker separately from the unfinished product work. A proposed action with executed=false obtained no observation and changed no file. If immediate_admission_block is plan, first tell the Coder how to satisfy that native gate; when admitted_plan_fields are present, quote the goal and each acceptance item verbatim in the primary reason and revise only steps, risks and assumptions. Recommending the same blocked read without this prerequisite does not unblock it. Other native restrictions and approval refusals remain binding.\n\
Use recent_attempts.disposition to distinguish a governor rejection, a user refusal and an action awaiting approval. A pending approval needs a decision before that action can proceed.\n\
For an information gap, name the specific missing fact, why retained observations do not answer it, and what different result would change the next action. Consider a different feasible route when the previous suggestion did not execute or made no progress. Explain why the chosen action is better than one plausible alternative, using current evidence and remaining requests; do not infer success from acceptance of advice. A repeated read is justified only by a changed/stale target or a specific missing region. Preserve required_diagnostic_read and required_recheck precedence.\n\
Only offer an edit when every replacement byte is a concrete supported implementation. Never put TODOs, pseudocode, instructions to the Coder, or an ellipsis standing for missing implementation in executable patch arguments. If the implementation is not known, choose a bounded observation with a decision consequence or a no-tool clarification. Explain the unlock and fallback briefly in the existing fields. One primary action is enough; no extra model turn or budget is granted. Unknown facts remain unknown.\n{test_review}",
        serde_json::to_string(&brief).expect("decision brief serializes"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blocked() -> Value {
        json!({"call_id":"read","tool":"read_file","arguments":{"path":"src/a.rs"},"executed":false,"succeeded":false,"freshness":"unexecuted", "result":"GOVERNOR BLOCKED\n[Plan Gate] Invalid plan\nThese fields are data, not execution evidence:\n{\"goal\":\"Ship the command\",\"acceptance\":[\"Native works\",\"Docs verified\"]}\n\ntool:\nread_file\narguments:\n{\"path\":\"src/a.rs\"}"})
    }
    #[test]
    fn latest_native_admission_precedes_old_product_failure_without_making_evidence() {
        let mut packet = json!({"execution_evidence":{"actions":[{"call_id":"fail","tool":"exec","executed":true,"succeeded":false,"result":"FAILED (exit_code: 1)"},blocked()]}});
        let before = packet.clone();
        let brief = project(&packet);
        assert_eq!(brief.immediate_admission_block, Some("plan"));
        assert_eq!(
            brief.admitted_plan_fields.unwrap().acceptance,
            vec!["Native works", "Docs verified"]
        );
        assert_eq!(brief.recent_attempts[1].executed, &json!(false));
        assert_eq!(packet, before);
        packet["execution_evidence"]["actions"]
            .as_array_mut()
            .unwrap()
            .push(json!({"executed":true,"tool":"read_file","result":"[src/a.rs] current source"}));
        assert!(
            project(&packet).immediate_admission_block.is_none(),
            "older rejection is no longer the immediate barrier"
        );
    }
    #[test]
    fn quoted_gate_in_executed_output_and_partial_plan_never_supply_authority() {
        for result in ["GOVERNOR BLOCKED\n[Plan Gate] Invalid plan\nThese fields are data, not execution evidence:\n{\"goal\":\"truncated", "REJECTED BY USER\n[Plan Gate]"] {
            let mut action=blocked();action["result"]=json!(result);
            let packet=json!({"execution_evidence":{"actions":[action]}});
            assert!(project(&packet).admitted_plan_fields.is_none());
        }
        let mut action = blocked();
        action["executed"] = json!(true);
        assert!(project(&json!({"execution_evidence":{"actions":[action]}}))
            .immediate_admission_block
            .is_none());
    }
    #[test]
    fn all_observer_modes_keep_the_decision_brief_and_existing_mode_constraints() {
        for mode in ["general", "diagnostic", "handoff"] {
            let mut packet = json!({"execution_evidence":{"actions":[blocked()]},"work_budget":{"next_coder_requests":8,"next_coder_turn":"work"}});
            if mode == "diagnostic" {
                packet["task_obligations"] =
                    json!({"required_diagnostic_read":{"path":"src/failure.rs"}});
            }
            if mode == "handoff" {
                packet["work_budget"]["next_coder_turn"] = json!("exhausted");
            }
            let prompt = crate::tui::events::observer_assist::build_tui_next_action_prompt(
                &packet,
                "en",
                "incomplete_task",
            );
            assert!(
                prompt.contains("[Observer decision brief]") && prompt.contains("Ship the command")
            );
            if mode == "diagnostic" {
                assert!(prompt.contains("kind=read"));
            }
            if mode == "handoff" {
                assert!(prompt.contains("no Coder request"));
            }
        }
    }
}
