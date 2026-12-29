//! A short decision brief derived from native receipts before prompt compaction.
//! It grants no authority, fabricates no patch, and changes no acceptance gate.
use crate::work_budget::ActionDisposition as Disposition;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::json;
use serde_json::Value;

mod outlook;
mod prior_assist;
pub(super) use outlook::current_read;
pub(crate) use outlook::{attach_read_window, focused_task_outlook, task_outlook};
pub(crate) use prior_assist::{first_native_action, previous_assist};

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
    observed_cli: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    absent_test: Option<&'a Value>,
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
    last_observed_read: Option<&'a Value>,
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
        observed_cli: packet["task_obligations"]["task_requirements"]["authored_tests"]
            .get("observed_cli")
            .filter(|v| v.is_object()),
        absent_test: packet["task_obligations"]["task_requirements"]["authored_tests"]
            .get("absent_test")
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
        last_observed_read: packet["execution_evidence"]
            .get("last_observed_read")
            .filter(|v| v.is_object()),
        diagnostic_followup: packet["task_obligations"]
            .get("diagnostic_followup")
            .filter(|value| value.is_object()),
    }
}

pub(crate) fn prompt(packet: &Value) -> String {
    let brief = project(packet);
    let follow_up = if brief.previous_assist_outcome.is_object() {
        "Compare previous_assist_outcome.first_native_action with the exact suggested action. The Coder's decision records intent. Use the recorded result to explain what changed or which prerequisite still blocks execution. A missing first action or result is unknown.\n"
    } else {
        ""
    };
    let observed = if brief.last_observed_read.is_some() {
        "last_observed_read lists the complete lines the Coder actually received. Use current retained evidence. If a decision needs missing lines, exact bytes absent from your excerpt, or fresh evidence after a change, request that window. Quote source only from retained text.\n"
    } else {
        ""
    };
    let plan = if brief.immediate_admission_block == Some("plan") {
        "Resolve the Plan Gate first. Quote the goal and each acceptance item verbatim from admitted_plan_fields when present. Revise only steps, risks and assumptions.\n"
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
            let preceding = if read["preceding_lines"].is_object() && read["previous_read_call_id"].is_string() {
                "The native windows in order are preceding_lines, previous_implementation_read and implementation_read. Compare the earlier and later branches together before requesting more source. "
            } else if read["preceding_lines"].is_object() {
                "Use preceding_lines together with implementation_read. Both contain native source. Request a further read only for a missing region. "
            } else { "" };
            format!(
                "{additional}{preceding}{} Quote the invariant to preserve in the primary reason. For one grounded change, propose one exact patch_file with kind=edit and unique search and replacement bytes from the source. When separate branches need edits, name each site and its control in reason, even if only one patch fits. Copy reused identifiers verbatim from the current source reads. If a binding is still missing, ask for the region that declares it. Cite the failed check and read IDs in based_on.\n",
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
        "Honor diagnosis, recheck and report-only obligations first. Compare quoted review_source with the named cases and shared rules. Would removing the intended validator leave a test green? Identify competing rejections and propose a passing control, one change and a public assertion. Duplicate a value without growing the collection. For a path-type test, preserve the recorded path and replace only that component. Point valid links at saved originals. Without executable test bytes, give a no-tool clarify with the case recipe or a bounded read for a missing fact. After a nonunique patch and target read, give a unique anchor or exact insertion site.\n"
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
    let sites = brief
        .authored_test_failure
        .and_then(|failure| failure["sites"].as_array());
    let input_check = if sites.is_some_and(|sites| {
        sites
            .iter()
            .any(|s| s["assertion"]["input_omissions"].is_object())
    }) {
        "Audit assertion.input_omissions in the Coder's test. Even for a required read, \
         start the primary reason with the omitted field, line, sum and conflicting expectation. \
         Check the user's rule and the data flow before recommending a correction. \
         Protect supplied tests and the omitted row. An assertion alone cannot justify new public keys.\n"
    } else {
        ""
    };
    let failure_site_guidance = brief.authored_test_failure.map_or(String::new(), |_| {
        use crate::tui::agent::task_obligations::{ASSERTION_GUIDANCE, FAILURE_SITE_GUIDANCE};
        let mut text = FAILURE_SITE_GUIDANCE.to_owned();
        if sites.is_some_and(|sites| sites.iter().any(|s| {
            s["assertion"]["input_omissions"]["next_lookup_to_check"].is_object()
        })) {
            text.push_str(crate::tui::agent::task_obligations::NEXT_LOOKUP_GUIDANCE);
        }
        if sites.is_some_and(|sites| sites.iter().any(|s| s["assertion"].is_object())) {
            text.push_str(ASSERTION_GUIDANCE);
            if input_check.is_empty() || sites.is_some_and(|sites| sites.iter().any(|s| s["assertion"]["key_difference"].is_object())) {
                text.push_str("In the primary reason, name the mismatched lookup and visible keys when present, and which side needs the next change.\n");
            }
        }
        text
    });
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
    let obligations = &packet["task_obligations"];
    let setup = &obligations["task_requirements"]["cargo_test_setup"];
    let ordinary_work = brief.next_coder_turn == "work"
        && obligations["required_diagnostic_read"].is_null()
        && obligations["required_recheck"].is_null()
        && obligations["report_repair"].is_null();
    let absent_test = if ordinary_work && setup.is_object() {
        let guidance = crate::tui::agent::task_obligations::cargo_setup_guidance(setup);
        format!("{guidance}For a test design without literal Rust, give a no-tool clarification naming a discriminating case and its control.\n")
    } else if ordinary_work && brief.absent_test.is_some() {
        "A native read found absent_test missing. Within scope and approval, create it before dependent checks. Offer one concrete case and its fixture control.\n".to_owned()
    } else {
        String::new()
    };
    let observed_cli = if brief.observed_cli.is_some() {
        crate::tui::agent::task_obligations::OBSERVED_CLI_GUIDANCE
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
    format!("{fixture_repair}{input_check}[Observer decision brief]\n{}\n{follow_up}{observed}{plan}{after_diagnosis}{comparison}{source_repair}{failure_site_guidance}{fixture_guidance}{caller_read}{test_guidance}{accepted_test}{link_review}{fixture_input}{observed_cli}{absent_test}{document_ending}{ordered_output}{explicit_cases}{nullable_comparisons}{unchanged_patch}\
Keep the admitted goal and acceptance criteria. In the primary reason cite what changed in native evidence, which obligation remains, and how the next result will decide the following action. For an information gap, name the missing fact and why the retained evidence cannot settle it. Choose one action that fits the remaining requests. Each pending exact check needs its own exec turn and receipt.\n\
Honor required_diagnostic_read, required_recheck and approval decisions. A governor refusal records no execution; pending approval needs a decision. Offer executable edits only with concrete supported bytes. Otherwise suggest a bounded observation or no-tool clarification.\n{test_review}",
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
