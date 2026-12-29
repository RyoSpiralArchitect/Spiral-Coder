//! Per-turn display hints derived from native task facts. Never edit a
//! returned tool call, select a completed criterion or invent a receipt.
use super::{Contract, Phase};
use crate::tui::agent;
use serde_json::{json, Value};

impl Contract {
    /// The first grounded edit should have the same field names as a retry.
    /// Do not supply observations or pre-author any of the Coder's claims.
    pub(in crate::tui::agent) fn native_turn_prompt(
        &self,
        plan: &agent::ActivePlan,
        work: &agent::task_obligations::TaskObligations,
        messages: &[Value],
    ) -> String {
        let requirements = &work.task_requirements;
        let mut prompt = self.turn_prompt(plan, requirements);
        if self.phase == Phase::Report
            && requirements.declared
            && work.citable_checks.is_empty()
            && !work.required_exact_checks.is_empty()
            && work
                .required_exact_checks
                .iter()
                .all(|check| self.pending_exact_checks.contains(check))
        {
            let references: Vec<_> = agent::acceptance_report::criteria(plan.as_ref())
                .into_iter()
                .map(|criterion| criterion["reference"].clone())
                .collect();
            if !references.is_empty() {
                let mapping = json!({"completed_acceptance":[], "remaining_acceptance":references, "acceptance_evidence":[]});
                prompt.push_str(&format!("\nEvery exact check is pending. A pre-edit pass belongs in the summary as history. Neither that command nor its @ID proves a criterion now. If no criterion has current proof, use these fields for an incomplete report and author the blocker in summary and the next action in next_steps.\n{mapping}"));
            }
        }
        if self.phase == Phase::Work
            && self.required_recheck.is_none()
            && requirements.pending_baselines.is_empty()
            && requirements.declared
            && !work.approval_barrier
            && work.report_repair.is_none()
            && work
                .repair_brief
                .as_ref()
                .is_some_and(|brief| brief.has_observed_source())
            && !messages.iter().any(|m| {
                m["role"] == "system"
                    && m["content"]
                        .as_str()
                        .is_some_and(|s| s.contains(agent::MUTATION_EVIDENCE_FORMAT))
            })
        {
            prompt.push_str("\nOnly for an existing-file edit, fill these exact fields from observed evidence before the single tool call. If anything is missing, inspect first.\n");
            prompt.push_str(agent::MUTATION_EVIDENCE_FORMAT);
        }
        prompt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_success_yields_an_incomplete_mapping_while_both_stale_citations_stay_rejected() {
        use crate::streaming::ToolCallData;
        use agent::{blocked_report, task_obligations, ActivePlan, ObservationEvidence, PlanBlock};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str();
        let check = "cargo test --locked -q";
        let task = json!({"version":1,"requirements":[{"id":"parse","description":"Fix parser",
            "artifacts":[{"path":"src/lib.rs","kind":"source"}],"checks":[{"command":check}]}]});
        let mut m = vec![
            json!({"role":"user","content":format!("Fix parser.\n<task_requirements>\n{task}\n</task_requirements>")}),
            json!({"role":"assistant","tool_calls":[{"id":"check","function":{"name":"exec","arguments":json!({"command":check}).to_string()}}]}),
            json!({"role":"tool","tool_call_id":"check","content":format!("OK (exit_code: 0)\ncwd: {}\nstdout:\ntest result: ok. 1 passed; 0 failed",root.unwrap())}),
        ];
        let plan = ActivePlan::Work(PlanBlock {
            goal: "repair".into(),
            steps: vec!["fix".into()],
            acceptance_criteria: vec!["tests pass".into(), "source changed".into()],
            risks: "none".into(),
            assumptions: "none".into(),
        });
        let turn = |messages: &[Value], requests| {
            let work = task_obligations::project_at(messages, None, root);
            Contract::project(
                Some(requests),
                &work.pending_exact_checks,
                &work.task_requirements,
            )
            .native_turn_prompt(&plan, &work, messages)
        };
        assert!(!turn(&m, 1).contains("Every exact check is pending"));
        m.extend([json!({"role":"assistant","tool_calls":[{"id":"edit","function":{"name":"write_file","arguments":r#"{"path":"src/lib.rs","content":"fn f(){}"}"#}}]}),
            json!({"role":"tool","tool_call_id":"edit","content":"OK: wrote 'src/lib.rs' (8 bytes)"})]);
        assert!(!turn(&m, 5).contains("Every exact check is pending"));
        let prompt = turn(&m, 1);
        let mut args: Value = serde_json::from_str(prompt.lines().last().unwrap()).unwrap();
        assert_eq!(
            args,
            json!({"completed_acceptance":[],"remaining_acceptance":["acceptance 1","acceptance 2"],"acceptance_evidence":[]})
        );
        args["summary"] = json!("The edit invalidated the check.");
        args["next_steps"] = json!("Rerun the exact check.");
        let prepare = |args: &Value| {
            blocked_report::prepare(
                &[ToolCallData {
                    id: "done".into(),
                    name: "done".into(),
                    arguments: args.to_string(),
                    thought_signature: None,
                }],
                plan.as_ref(),
                &m,
                None,
                root,
                &ObservationEvidence::default(),
            )
            .unwrap()
        };
        let report = prepare(&args).unwrap();
        assert_eq!(report.pending_exact_checks, [check]);
        for stale in [check, "@required-1"] {
            args["completed_acceptance"] = json!(["acceptance 1"]);
            args["remaining_acceptance"] = json!(["acceptance 2"]);
            args["acceptance_evidence"] = json!([{"criterion":"acceptance 1","command":stale}]);
            assert!(prepare(&args).is_err());
        }
    }

    #[test]
    fn existing_source_edit_format_appears_once_only_on_an_open_work_turn() {
        use crate::tui::agent::{task_obligations, ActivePlan, MUTATION_EVIDENCE_FORMAT};
        let task = json!({"version":1,"requirements":[{"id":"parse","description":"Fix parser",
            "artifacts":[{"path":"src/lib.rs","kind":"source"}],
            "checks":[{"command":"cargo test --locked -q"}]}]});
        let mut m = vec![
            json!({"role":"user","content":format!("Fix parser.\n<task_requirements>\n{task}\n</task_requirements>")}),
        ];
        let projected = |messages: &[Value]| task_obligations::project(messages, None);
        let unopened = projected(&m);
        let contract = |n| {
            Contract::project(
                Some(n),
                &unopened.pending_exact_checks,
                &unopened.task_requirements,
            )
        };
        let format_count =
            |turn: Contract, work: &task_obligations::TaskObligations, messages: &[Value]| {
                turn.native_turn_prompt(&ActivePlan::Missing, work, messages)
                    .matches(MUTATION_EVIDENCE_FORMAT)
                    .count()
            };
        assert_eq!(format_count(contract(6), &unopened, &m), 0);
        m.extend([
            json!({"role":"assistant","tool_calls":[{"id":"r","function":{"name":"read_file","arguments":r#"{"path":"src/lib.rs"}"#}}]}),
            json!({"role":"tool","tool_call_id":"r","content":"[src/lib.rs] (1 lines, 8 bytes)\nfn f(){}"}),
        ]);
        let mut observed = projected(&m);
        assert_eq!(format_count(contract(6), &observed, &m), 1);
        assert_eq!(format_count(contract(1), &observed, &m), 0);
        assert_eq!(
            format_count(
                contract(6).with_recheck(Some("cargo test --locked -q".into())),
                &observed,
                &m
            ),
            0
        );
        m.push(json!({"role":"system","content":MUTATION_EVIDENCE_FORMAT}));
        assert_eq!(format_count(contract(6), &observed, &m), 0);
        m.pop();
        observed.approval_barrier = true;
        assert_eq!(format_count(contract(6), &observed, &m), 0);
        observed.approval_barrier = false;
        observed
            .task_requirements
            .pending_baselines
            .push("cargo test --locked -q".into());
        assert_eq!(format_count(contract(6), &observed, &m), 0);
    }
}
