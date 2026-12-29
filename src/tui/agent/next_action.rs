//! A derived wire contract, not completion evidence or new persistent state.
use super::requirement_proof::Status;
use crate::streaming::ToolCallData;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Work,
    Diagnose,
    Report,
}

#[derive(Debug, Serialize)]
pub(super) struct Contract {
    phase: Phase,
    coder_requests_remaining: Option<usize>,
    max_native_tool_calls_per_response: usize,
    pending_exact_checks: Vec<String>,
    pending_artifact_paths: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    required_recheck: Option<String>,
    required_diagnostic_read: Option<super::recovery_focus::DiagnosticRead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preferred_verification: Option<String>,
}

impl Contract {
    pub(super) fn with_report_closeout(mut self, closeout: bool) -> Self {
        if closeout {
            self.phase = Phase::Report;
            self.preferred_verification = None;
        }
        self
    }

    pub(super) fn project(
        remaining: Option<usize>,
        pending: &[String],
        requirements: &Status,
    ) -> Self {
        let proof_ready = requirements.declared
            && requirements.pending.is_empty()
            && requirements.pending_baselines.is_empty()
            && pending.is_empty();
        // Undeclared interactive tasks may intentionally use one request for a
        // repair/resume step. Only explicit task contracts opt into reservation.
        let report =
            requirements.declared && remaining.is_some_and(|n| n == 1 || (n <= 3 && proof_ready));
        Self {
            phase: if report { Phase::Report } else { Phase::Work },
            coder_requests_remaining: remaining,
            max_native_tool_calls_per_response: 1,
            pending_exact_checks: pending.to_vec(),
            pending_artifact_paths: requirements.pending_artifact_paths.clone(),
            required_recheck: None,
            required_diagnostic_read: None,
            preferred_verification: if !report
                && requirements.pending_artifact_paths.is_empty()
                && requirements.pending_baselines.is_empty()
            {
                super::task_obligations::pending_format_check(pending).map(str::to_owned)
            } else {
                None
            },
        }
    }

    pub(super) fn with_diagnostic_read(
        mut self,
        read: Option<super::recovery_focus::DiagnosticRead>,
    ) -> Self {
        if self.phase == Phase::Work && read.is_some() {
            self.phase = Phase::Diagnose;
            self.preferred_verification = None;
        }
        self.required_diagnostic_read = read;
        self
    }

    pub(super) fn with_recheck(mut self, command: Option<String>) -> Self {
        if self.phase == Phase::Work {
            if command.is_some() {
                self.preferred_verification = None;
            }
            self.required_recheck = command;
        }
        self
    }

    pub(super) fn report_only(&self) -> bool {
        self.phase == Phase::Report
    }

    pub(super) fn recheck(&self) -> Option<&str> {
        self.required_recheck.as_deref()
    }

    pub(super) fn tools(&self, all: &Value) -> Value {
        if self.phase == Phase::Work {
            let mut tools = all.clone();
            if !self.pending_artifact_paths.is_empty() {
                for tool in tools.as_array_mut().into_iter().flatten() {
                    if tool["function"]["name"] == "exec" {
                        if let Some(description) = tool["function"]["description"].as_str() {
                            tool["function"]["description"] = json!(format!("{description} Use the native file tools to edit a pending_artifact_paths target. A shell write cannot supply its required file-edit receipt. Use exec for checks and inspection."));
                        }
                    }
                }
            }
            return tools;
        }
        let mut tools = json!(all
            .as_array()
            .expect("tool definitions are an array")
            .iter()
            .filter(|tool| tool["function"]["name"] == "done"
                || (self.phase == Phase::Diagnose && tool["function"]["name"] == "read_file"))
            .cloned()
            .collect::<Vec<_>>());
        if self.phase == Phase::Diagnose {
            let read = self
                .required_diagnostic_read
                .as_ref()
                .expect("diagnostic read");
            for tool in tools.as_array_mut().expect("tool array") {
                if tool["function"]["name"] == "read_file" {
                    tool["function"]["parameters"]["properties"]["path"]["enum"] =
                        json!([read.path]);
                }
            }
        }
        tools
    }

    /// The first grounded edit should have the same field names as a retry.
    /// Do not supply observations or pre-author any of the Coder's claims.
    pub(super) fn native_turn_prompt(
        &self,
        plan: &super::ActivePlan,
        work: &super::task_obligations::TaskObligations,
        messages: &[Value],
    ) -> String {
        let requirements = &work.task_requirements;
        let mut prompt = self.turn_prompt(plan, requirements);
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
                        .is_some_and(|s| s.contains(super::MUTATION_EVIDENCE_FORMAT))
            })
        {
            prompt.push_str("\nOnly for an existing-file edit, fill these exact fields from observed evidence before the single tool call. If anything is missing, inspect first.\n");
            prompt.push_str(super::MUTATION_EVIDENCE_FORMAT);
        }
        prompt
    }

    pub(super) fn turn_prompt(&self, plan: &super::ActivePlan, requirements: &Status) -> String {
        let mut prompt = self.prompt();
        if !requirements.declared || self.phase != Phase::Work || self.required_recheck.is_some() {
            return prompt;
        }
        match plan {
            super::ActivePlan::Work(_) => prompt.push_str(
                "\nA work plan is active. For a covered step omit <plan> and match the <think> step and tool to the call. If revising steps, keep the exact goal and each ordered acceptance item on its own line.",
            ),
            super::ActivePlan::Missing => prompt.push_str(
                "\nIn the first <plan>, use the Task summary's exact subject and constraints in the goal. Cover the full requested behavior and deliverables.",
            ),
            super::ActivePlan::CloseoutOnly(_) => {}
        }
        if let Some(setup) = &requirements.cargo_test_setup {
            let setup = json!(setup);
            prompt.push_str(&format!(
                "\n[Cargo test setup]\n{setup}\n{}",
                super::task_obligations::cargo_setup_guidance(&setup)
            ));
        } else if let Some(absent) = requirements
            .authored_tests
            .as_ref()
            .and_then(|tests| tests.absent_test.as_ref())
        {
            prompt.push_str(&format!("\nA native read found {} absent. Within scope and approval, author this test with write_file before a check that depends on it. If blocked, name the missing fact.", json!(absent.path)));
        }
        if self.coder_requests_remaining == Some(2) && requirements.pending_baselines.is_empty() {
            prompt.push_str(
                "\nLast work call before the report. Prefer one self-contained change or a check whose inputs are ready. Avoid leaving half an edit that requires a later patch to compile. Carry unverified work into the report.",
            );
        }
        prompt
    }

    fn prompt(&self) -> String {
        let action = if self.phase == Phase::Report {
            "Only done is available now. Author the requested report from retained native evidence. If anything remains unverified, list it in remaining_acceptance, explain the blocker in summary, and supply the concrete next action in next_steps. This produces a BLOCKED terminal report and one Observer diagnosis, not a successful done. This restriction does not certify completion or bypass any gate. Do not claim unexecuted checks passed."
        } else if self.phase == Phase::Diagnose {
            "The current failed check requires a fresh read_file of required_diagnostic_read.path before any repair. Only that read and done are offered now. A read before this failure, another path, and Observer advice cannot discharge it. Read the exact path; it locates the failing assertion and is not permission to edit a supplied test. A successful native read reopens the work tools, while the failed check and pending artifacts remain unresolved. If the read fails, ordinary diagnosis tools reopen. If blocked, author done with remaining_acceptance, a blocker summary and concrete next_steps. No check is certified by reading."
        } else if self.required_recheck.is_some() {
            "A repair has landed. Before proposing more edits, execute required_recheck at tool_root, using the matching check_id alone when offered. Keep the admitted goal and acceptance criteria. If no replan is required, continue under the existing plan; put the next step in think. A configured automatic test cannot clear this different failure. Read or report a real blocker when needed. Only the native result can clear the failure; finish the remaining artifacts and repeat final checks after the last change."
        } else {
            "Choose exactly one native function call. Keep required plan/think/reflect/impact blocks in assistant text alongside that call; text or XML is not tool execution. pending_artifact_paths are required artifacts without a successful native edit, not a claim that all other behavior is correct. After diagnosis, address the remaining task artifacts before the final exact checks; preserve the user's edit restrictions. After the final mutation, execute each pending exact verification command before a successful done; automatic checks are not a substitute. Leave one Coder request for your authored done report. If blocked, use done with nonempty remaining_acceptance, a blocker summary, and concrete next_steps; this terminates incomplete without clearing obligations."
        };
        let format_hint = self.preferred_verification.as_deref()
            .filter(|_| self.phase == Phase::Work && self.required_recheck.is_none())
            .map(|command| format!("\nPrefer the pending formatting check `{command}` before the expensive final checks. If formatting needs an edit, finish it before collecting final proof; then every required check needs a current result. This is a suggested order."))
            .unwrap_or_default();
        let allowance = match self.coder_requests_remaining {
            Some(remaining) => format!(
                "Current shared Coder allowance before this request: {remaining} model requests. "
            ),
            None => "No shared Coder allowance is specified by this contract. ".into(),
        };
        format!(
            "[Next action contract]\n{}\n{allowance}max_native_tool_calls_per_response=1 limits each response, not the total remaining work. A Coder slice may yield to Observer while shared allowance remains. Use this current allowance instead of historical budget claims; the phase and offered tools still control this response.\n{action}{format_hint}",
            serde_json::to_string(self).expect("contract serializes")
        )
    }

    pub(super) fn rejection(&self, calls: &[ToolCallData]) -> Option<String> {
        if self.phase == Phase::Diagnose {
            let read = self
                .required_diagnostic_read
                .as_ref()
                .expect("diagnostic read");
            let permitted = calls.len() == 1
                && (calls[0].name == "done"
                    || (calls[0].name == "read_file"
                        && serde_json::from_str::<Value>(&calls[0].arguments)
                            .ok()
                            .is_some_and(|args| args["path"] == read.path)));
            if !permitted {
                return Some(format!("[Diagnostic action] Read the current failure with read_file path={}. No proposed tool executed. Prior reads and Observer advice cannot replace this fresh observation. The failed check and required artifacts stay pending. If blocked, use done to report remaining work truthfully.", json!(read.path)));
            }
        }
        if self.phase == Phase::Report
            && (calls.is_empty() || calls.iter().any(|c| c.name != "done"))
        {
            Some("[Closeout action] Only a native done call is available for this request. No proposed tool executed. Report verified items and remaining work truthfully; the existing proof and acceptance gates still apply.".into())
        } else {
            None
        }
    }

    pub(super) fn rejection_gate(&self) -> &'static str {
        if self.phase == Phase::Diagnose {
            "diagnostic_action"
        } else {
            "closeout_action"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn shell_edit_guidance_follows_the_original_file_receipt_obligation() {
        let all = json!([{"function":{"name":"exec","description":"Run a command."}},{"function":{"name":"patch_file","description":"Patch a file."}}]);
        let mut status = Status::default();
        assert_eq!(Contract::project(Some(12), &[], &status).tools(&all), all);
        status.pending_artifact_paths.push("docs/guide.md".into());
        let tools = Contract::project(Some(12), &[], &status).tools(&all);
        assert!(tools[0]["function"]["description"]
            .as_str()
            .unwrap()
            .contains("file-edit receipt"));
        assert_eq!(tools[1], all[1]);
        assert_eq!(all[0]["function"]["description"], "Run a command.");
    }

    #[test]
    fn one_call_response_and_slice_do_not_mean_one_remaining_task_request() {
        use crate::work_budget::{BudgetPolicy, WorkBudget};
        let budget = WorkBudget::new("unfinished task", 32, None);
        budget
            .configure(BudgetPolicy {
                observer_reserved_requests: 8,
                transport_repair_limit: 4,
            })
            .unwrap();
        for role in ["coder"; 6].into_iter().chain(["observer"; 3]) {
            drop(budget.begin(role, &Value::Null).unwrap());
        }
        let slice = budget.with_observer_return(1);
        assert_eq!(slice.slice_remaining("coder"), 1);
        assert_eq!(slice.remaining_for("coder"), 18);
        let before = serde_json::to_value(budget.snapshot()).unwrap();
        let contract = Contract::project(
            Some(slice.remaining_for("coder")),
            &["test".into()],
            &Status::default(),
        );
        assert_eq!(contract.phase, Phase::Work);
        let wire = serde_json::to_value(&contract).unwrap();
        assert_eq!(wire["coder_requests_remaining"], 18);
        assert_eq!(wire["max_native_tool_calls_per_response"], 1);
        assert!(wire.get("max_native_tool_calls").is_none());
        assert!(contract.prompt().contains("18 model requests"));
        let tools = json!([{"function":{"name":"exec"}}, {"function":{"name":"done"}}]);
        assert_eq!(contract.tools(&tools), tools);
        assert_eq!(serde_json::to_value(budget.snapshot()).unwrap(), before);
        let mut declared = Status::default();
        declared.declared = true;
        assert_eq!(
            Contract::project(Some(1), &[], &declared).phase,
            Phase::Report
        );
    }

    #[test]
    fn formatting_preference_keeps_baseline_diagnosis_and_verification_gates() {
        let checks = vec!["cargo test -q".into(), "cargo fmt --all -- --check".into()];
        let mut status = Status::default();
        status.declared = true;
        let contract = Contract::project(Some(8), &checks, &status);
        assert_eq!(
            contract.preferred_verification.as_deref(),
            Some(checks[1].as_str())
        );
        let verify = ToolCallData {
            id: "ordinary-check".into(),
            name: "exec".into(),
            arguments: json!({"command":"cargo test -q"}).to_string(),
            thought_signature: None,
        };
        assert!(
            contract.rejection(&[verify]).is_none(),
            "the preferred order adds no execution gate"
        );
        assert_eq!(contract.pending_exact_checks, checks);
        assert!(Contract::project(Some(8), &checks, &status)
            .with_recheck(Some("cargo test -q".into()))
            .preferred_verification
            .is_none());
        status.pending_baselines.push("cargo test -q".into());
        assert!(Contract::project(Some(8), &checks, &status)
            .preferred_verification
            .is_none());
        status.pending_baselines.clear();
        status.pending_artifact_paths.push("source.rs".into());
        assert!(Contract::project(Some(8), &checks, &status)
            .preferred_verification
            .is_none());
    }

    #[test]
    fn diagnosis_never_consumes_the_reserved_final_report_or_changes_proof() {
        let mut status = Status::default();
        status.declared = true;
        let read = || {
            Some(super::super::recovery_focus::DiagnosticRead {
                path: "tests/check.py".into(),
                failed_check: "python3 tests/check.py".into(),
            })
        };
        let pending = vec!["python3 tests/check.py".into()];
        let final_request =
            Contract::project(Some(1), &pending, &status).with_diagnostic_read(read());
        assert_eq!(final_request.phase, Phase::Report);
        let tools = json!([{"function":{"name":"read_file","parameters":{"properties":{"path":{"type":"string"}}}}}, {"function":{"name":"done"}}, {"function":{"name":"exec"}}]);
        assert_eq!(
            final_request.tools(&tools),
            json!([{"function":{"name":"done"}}])
        );
        let diagnostic = Contract::project(Some(3), &pending, &status).with_diagnostic_read(read());
        let call = |tool: &str, args: Value| ToolCallData {
            id: "request".into(),
            name: tool.into(),
            arguments: args.to_string(),
            thought_signature: None,
        };
        assert!(diagnostic
            .rejection(&[call("read_file", json!({"path":"docs/usage.md"}))])
            .is_some());
        assert!(diagnostic
            .rejection(&[call("exec", json!({"command":"python3 tests/check.py"}))])
            .is_some());
        assert!(diagnostic
            .rejection(&[call("read_file", json!({"path":"tests/check.py"}))])
            .is_none());
        assert!(diagnostic
            .rejection(&[call("done", json!({"remaining_acceptance":["check"]}))])
            .is_none());
        assert_eq!(diagnostic.pending_exact_checks, pending);
        assert_eq!(status.pending_baselines, Vec::<String>::new());
    }
    #[test]
    fn planning_guidance_distinguishes_work_from_closeout_and_respects_recovery() {
        use super::super::{ActivePlan, PlanBlock};
        let plan = PlanBlock {
            goal: "Repair a CLI".into(),
            steps: vec!["Read".into(), "Edit".into(), "Verify".into()],
            acceptance_criteria: vec!["CLI works".into()],
            risks: "Bad fixtures".into(),
            assumptions: "CLI builds".into(),
        };
        let mut status = Status::default();
        status.declared = true;
        let pending = vec!["cargo test".to_string()];
        let work = ActivePlan::Work(plan.clone());
        let contract = |n| Contract::project(Some(n), &pending, &status);
        assert!(contract(10)
            .turn_prompt(&ActivePlan::Missing, &status)
            .contains("first <plan>"));
        assert!(contract(10)
            .turn_prompt(&work, &status)
            .contains("omit <plan>"));
        assert_eq!(
            contract(10).turn_prompt(&ActivePlan::CloseoutOnly(plan), &status),
            contract(10).prompt()
        );
        assert!(contract(2)
            .turn_prompt(&work, &status)
            .contains("Last work call"));
        assert_eq!(
            contract(1).turn_prompt(&work, &status),
            contract(1).prompt()
        );
        let recheck = contract(2).with_recheck(Some("cargo test".into()));
        assert_eq!(recheck.turn_prompt(&work, &status), recheck.prompt());
        let undeclared = Status::default();
        assert_eq!(
            contract(2).turn_prompt(&work, &undeclared),
            contract(2).prompt()
        );
    }

    #[test]
    fn only_the_shared_cap_or_declared_current_proof_selects_report() {
        let all = json!([{"function":{"name":"exec"}}, {"function":{"name":"done"}}]);
        let mut status = Status::default();
        status.declared = true;
        for (remaining, checks, expected) in [
            (None, vec![], Phase::Work),
            (Some(4), vec![], Phase::Work),
            (Some(3), vec![], Phase::Report),
            (Some(3), vec!["test".into()], Phase::Work),
            (Some(1), vec!["test".into()], Phase::Report),
        ] {
            let contract = Contract::project(remaining, &checks, &status);
            assert_eq!(contract.phase, expected);
            assert_eq!(
                contract.tools(&all).as_array().unwrap().len(),
                if expected == Phase::Report { 1 } else { 2 }
            );
        }
        for missing in ["artifact", "baseline"] {
            let mut status = Status::default();
            status.declared = true;
            if missing == "artifact" {
                status.pending.push(missing.into());
            } else {
                status.pending_baselines.push(missing.into());
            }
            assert_eq!(Contract::project(Some(2), &[], &status).phase, Phase::Work);
        }
        assert_eq!(
            Contract::project(Some(2), &[], &Status::default()).phase,
            Phase::Work
        );
        assert_eq!(
            Contract::project(Some(1), &[], &Status::default()).phase,
            Phase::Work
        );
    }
}
