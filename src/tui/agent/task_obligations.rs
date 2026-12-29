//! One derived task view for Coder, Observer and the browser. No new authority,
//! execution evidence or durable state is created by this projection.
use super::{evidence_packet, final_handoff, task_harness};
use serde::Serialize;
use serde_json::Value;

/// Share the same scheduling advice with both roles. Never copy a path or a
/// command from a caller-supplied Observer packet into instructions.
pub(crate) fn cargo_setup_guidance(setup: &Value) -> String {
    let mut guidance = String::new();
    if setup["missing_on_disk"] == true {
        guidance.push_str("The declared test_path is absent. Skip further existence checks. Create the scoped test with write_file before its Cargo check. Reuse the observed sibling launcher and fixture. Copy serialized values exactly from their definitions, including state constants. Assert only the requested public behavior. Avoid assuming internal positions, row layout or wording. If a rule still lacks a source fix, name the branch and test it. Keep all approval and recovery gates. ");
    }
    if setup["example_output_requested"] == true {
        if setup["output_probe"]["current_success"] == true {
            guidance.push_str("The probe exited successfully. Check its actual output for each requested input and field. Exit status alone establishes no example. ");
        } else if setup["output_probe"].is_object() {
            guidance.push_str("Before editing the guide, if observations are missing and permitted, use exec with output_probe.command (-- --nocapture). This diagnostic cannot replace the final checks. ");
        } else {
            guidance.push_str("Build each guide example as its own exact input, separate from broader controls. Print labeled excerpts of the real parsed CLI outputs for capture with -- --nocapture. ");
        }
        guidance.push_str("Use only measured fields for matching inputs. Repeat every required check after the guide edit. ");
    }
    guidance
}

pub(crate) const OBSERVED_CLI_GUIDANCE: &str = "observed_cli records the exact env! key used to launch a binary in a sibling test. Reuse that key for the same CLI. Verify public fields and avoid assuming diagnostic wording the task did not specify.\n";

pub(crate) const EXPLICIT_TEST_CASE_GUIDANCE: &str = "For each explicit_cases item in the original test requirement, identify the input that isolates it, the verified positive control, and the current public test that distinguishes the two outcomes. Implement missing cases while there is room for an edit and verification. A case map cites test functions; the assertions determine what they actually cover.\n";
pub(crate) const FIXTURE_INPUT_GUIDANCE: &str = "fixture_input links the pending test to a JSON input actually named by its fixture helper. If the record layout is the missing fact, inspect data_path once or reuse data_read_call_id. Use the prescribed producer to build a valid control for one explicit case, check its public result, then change only the condition under test. The sample describes one fixture. Follow the current diagnosis and recheck first.\n";
pub(crate) const NULLABLE_COMPARISON_GUIDANCE: &str = "For a nullable_comparison, write down what each recorded side must contain when the underlying input is present and when it is absent. From valid controls for both states, change one recorded side or one component at a time, including known-to-null and null-to-known mismatches. Check the constraints on still-known data before propagating an unknown result. Follow the original rule for which fields must agree.\n";

pub(crate) const DOCUMENT_ENDING_GUIDANCE: &str = "For a requested append, document_ending.read_file gives the last lines of a pending document. Use those bytes for a unique patch_file or apply_diff anchor and preserve the original text. A shell write cannot supply the required native edit receipt. If the text already exists, check the actual outstanding change before adding another copy.\n";
pub(crate) const ORDERED_OUTPUT_GUIDANCE: &str = "When the task promises ordered or linked records, exercise the public interface with two distinguishable valid records from the real fixture or producer. Compare the ordered identities and their associated values on parsed output. A single record cannot exercise order.\n";

/// Applies only to the specific source revision containing the quoted call.
pub(crate) const LINK_FIXTURE_GUIDANCE: &str = "In review_source.link_fixture, function and literal_target identify a direct call in this Rust test revision. Inspect that fixture: can a missing target alone produce its asserted public result? Compare the unchanged passing fixture with a link at the same path to the saved original component. Verify the original data are reachable through the link before calling the public interface. Take the expected outcome from the linked requirement. Preserve any separately requested dangling case. If equivalent assertions already exist, cite them and move on. Keep platform-specific setup and its callers under matching platform conditions.\n";

pub(crate) const ACCEPTED_TEST_GUIDANCE: &str = "authored_tests.accepted_review retains the focused test comparison the Coder accepted for this file. While a mandatory diagnosis or recheck is open, carry the comparison forward. On the next ordinary work turn after repair, return to that file before the final check sweep. resumed_after identifies a formerly failing declared check that just passed. When available, make the agreed assertion the next edit or explain what evidence supersedes it. Use the quoted reason and current assertions to implement the agreed comparison or explain an override. An edit retires the reminder; only the assertions and checks establish coverage.\n";
/// Show a discriminating control only for behavior linked to this test file.
pub(crate) fn test_controls<'a>(ordered: bool, cases: impl Iterator<Item = &'a str>) -> String {
    let mut text = String::new();
    if ordered {
        text.push_str(ORDERED_OUTPUT_GUIDANCE);
        text.push_str("Preserve the producer's links and counts when extending the fixture. If the public result returns records, derive the expected sequence of positions and identities from the fixture, then compare that sequence in order.\n");
    }
    if cases.into_iter().any(names_symbolic_link) {
        text.push_str("For a requested symbolic link case, compare the ordinary valid component with a link at the same path to its saved, existing contents. Assert the public outcome specified for that link. A dangling target also tests missing data; keep a requested dangling case separately.\n");
    }
    text
}

pub(in crate::tui::agent) fn names_symbolic_link(case: &str) -> bool {
    let case = case.to_ascii_lowercase();
    let mut previous = "";
    case.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|word| {
            let found = matches!(word, "symlink" | "symlinks")
                || (previous == "symbolic" && matches!(word, "link" | "links"));
            previous = word;
            found
        })
}

pub(crate) use super::recovery_focus::{
    fixture_repair_prompt, FAILURE_SITE_GUIDANCE, FIXTURE_CONTEXT_GUIDANCE,
};

pub(crate) const ASSERTION_GUIDANCE: &str = "Quote assertion.left and assertion.right in their printed order. Identify which is measured from the test line. For counts, reconcile each fixture entry, including omitted fields and defaults. A key_difference compares a test lookup with one observed json! object. Check the original contract and trace the emitted value. If the test assumed an unsupported key, fix the authored assertion before expanding the product output. A source excerpt alone cannot prove the runtime result. Follow the mandatory read or recheck first.\n";

pub(crate) const INPUT_OMISSIONS_GUIDANCE: &str = "Audit assertion.input_omissions in the test you edited. Verify any if_default calculation against the user's rule and actual data flow. Preserve the omitted row. Correct faulty authored expectations within scope. An assertion alone cannot justify new public keys. Protect supplied tests.\n";

pub(crate) const NEXT_LOOKUP_GUIDANCE: &str = "The next_lookup_to_check assertion follows the panic and is unmeasured. Its key is absent from the displayed object. Check where the producer actually emits that value before suggesting an edit. Preserve coverage and rerun the original check.\n";

pub(crate) const SUBTEST_GUIDANCE: &str = "Use reported_subtests as quoted observations from the latest failed check. Trace each row through the test setup to its controlling source condition. Name which rows the next edit addresses, which control must keep passing, and which rows still need a separate change or read. For a patch suggestion, compare its literal search and replacement before claiming coverage. Keep changes needed elsewhere in the remaining work. Rerun the original exact check to measure coverage.";
pub(crate) const UNCHANGED_PATCH_GUIDANCE: &str = "unchanged_after_patch records the same labeled assertions before and after one successful source edit. Trace one failing input from the public entry to the edited branch. Inspect the caller or earlier return that selects the branch, and how its result is consumed. Identify a bounded observation that distinguishes a skipped branch from an ineffective change before revising the same helper again. If caller is present, inspect its quoted guarded error arm at error_arm_line. Follow the edited function through via, when present, to the caller. Compare the error actually propagated with the condition that converts it to the public result. Use caller.read_file for missing context before another change to the helper. The matching results alone do not identify the cause.";

pub(crate) const DIAGNOSTIC_FOLLOWUP_GUIDANCE: &str = "The native diagnostic_followup links the current failed check with a completed read of its failure location. Use the returned observations to state the specific missing fact. Choose one different bounded observation that could distinguish likely causes, such as comparing the actual and expected result for the one failing case. A different file or line range must address an identified gap. If current evidence already supports a repair, make it in the allowed scope. Keep the original check pending for after the repair. The read and this comparison supply no completion proof.";
pub(crate) const SOURCE_REPAIR_GUIDANCE: &str = "Use the linked failed check, test read and implementation read to identify the accepted control, the single changed condition, and what the repair must preserve. When a declaration is visible but its use site is missing, search for its qualified name inside that file and read the matching lines. Use known evidence for validation and preserve the output contract for fields still unknown. Map each original behavior rule to its controlling branch, including those outside the reproducer. For several observed sites in one file, consider a single apply_diff with separate grounded hunks. Check how a changed value is consumed, including any borrow or type change. Use a shared rule only for matching preconditions. Name any remaining branch and a test that would expose it. Recheck both outcomes with the original exact command after the edit. These reads grant no proof or approval.";
const UNITTEST_COMPARISON_GUIDANCE: &str = "When diagnostic_followup.unittest_comparison is present, its arguments are a runnable exec for the single failing method. If the clipped assertion difference is the missing fact, select diagnostic_followup.comparison_check_id alone with exec when the available tool offers check_id. Otherwise use the exact full arguments from the specified cwd. Include any checks_to_refresh in the remaining verification work. The minus and plus lines are the first and second operands of the observed assertion. Use the test read to identify actual and expected. A nonzero exit can still reveal the difference. Use the differing fields to locate the source to repair. Keep the original exact check pending.";
const AUTHORED_TEST_GUIDANCE: &str = "For each case in task_requirements.authored_tests, start with a passing fixture, change one condition and assert the public result. Would the test catch removal of the intended check? For uniqueness, duplicate an existing value while preserving counts and other fields. For order, linkage or identity, compare two distinct valid records in order. To test a path type, preserve its recorded path and replace only that component. Use the original contents for a valid symlink. Isolate dangling links and missing data. Match shared_requirements to code branches. Treat review_source as context. Edits still require native evidence and approval. Fill assertion gaps before final checks and report remaining gaps.\n";

#[derive(Debug, Serialize)]
pub(crate) struct TaskObligations {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_blocked_report: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iteration_handoff: Option<super::iteration_handoff::Note>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum_delivery: Option<super::requirement_proof::DeliveryFloor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_memory: Option<super::strategy_memory::View>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_patch: Option<super::deferred_edit::diagnosis::NextAction>,
    pub work_progress: super::work_progress::WorkProgress,
    pub artifact_scope: Option<crate::task_scope::ArtifactScope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explicit_edit_paths: Option<super::explicit_edit_scope::Scope>,
    pub required_exact_checks: Vec<String>,
    pub pending_exact_checks: Vec<String>,
    pub final_answer: Value,
    pub latest_action_feedback: Option<evidence_packet::ActionEvidence>,
    pub pending_recovery: Vec<String>,
    #[serde(skip)]
    pub(crate) check_integration_advice: bool,
    #[serde(skip)]
    pub(crate) approval_barrier: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authored_test_failure: Option<super::recovery_focus::AuthoredTestFailure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_recheck: Option<String>,
    pub required_diagnostic_read: Option<super::recovery_focus::DiagnosticRead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_followup: Option<super::recovery_focus::DiagnosticFollowup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_probe: Option<super::context_compaction::role_memory::input_probe::InputProbe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior_failed_revision:
        Option<super::context_compaction::role_memory::failed_revision::FailedRevision>,
    pub acceptance_criteria: Vec<Value>,
    pub current_commands: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub citable_checks: Vec<super::check_catalog::Check>,
    pub task_requirements: super::requirement_proof::Status,
    pub repair_brief: Option<super::repair_brief::RepairBrief>,
    pub report_repair: Option<super::report_repair::ReportRepair>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deferred_edit: Option<super::deferred_edit::Proposal>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CoderTurn {
    Exhausted,
    ReportOnly,
    Work,
}

pub(crate) fn pending_format_check(pending: &[String]) -> Option<&str> {
    pending.iter().map(String::as_str).find(|command| {
        matches!(
            *command,
            "cargo fmt --all -- --check" | "cargo fmt -- --check"
        )
    })
}

impl TaskObligations {
    /// The last declared guide needs an observation before an existing-file edit.
    /// Use the same native path support as the Coder's evidence gate.
    pub(crate) fn unobserved_pending_guide(
        &self,
        messages: &[Value],
        path: &str,
        root: Option<&str>,
    ) -> Option<String> {
        let path = crate::task_scope::relative_path(path, root)?;
        let [pending] = self.task_requirements.pending_artifact_paths.as_slice() else {
            return None;
        };
        if pending != &path
            || self.approval_barrier
            || !self.task_requirements.pending_baselines.is_empty()
            || self.required_diagnostic_read.is_some()
            || self.required_recheck.is_some()
            || self.report_repair.is_some()
        {
            return None;
        }
        let contract =
            super::requirement_proof::parse(crate::task_origin::root_user_text(messages))
                .ok()??;
        if !contract.declares_only_markdown_document(&path) {
            return None;
        }
        let current = crate::task_origin::current_task_messages(messages);
        let observations = super::evidence_collect::collect_observation_evidence(current);
        (!super::evidence_collect::observation_supports_target_path(&path, &observations))
            .then_some(path)
    }

    pub(crate) fn declares_test(&self, path: &str) -> bool {
        self.task_requirements
            .authored_tests
            .as_ref()
            .is_some_and(|tests| tests.contains(path))
    }

    pub(crate) fn can_offer_test_recipe(&self, remaining: Option<usize>) -> bool {
        !self.approval_barrier
            && self.required_diagnostic_read.is_none()
            && self.required_recheck.is_none()
            && self.report_repair.is_none()
            && remaining.is_none_or(|requests| self.coder_turn(requests) == CoderTurn::Work)
    }

    pub(crate) fn coder_turn(&self, remaining: usize) -> CoderTurn {
        if remaining == 0 {
            CoderTurn::Exhausted
        } else if super::next_action::Contract::project(
            Some(remaining),
            &self.pending_exact_checks,
            &self.task_requirements,
        )
        .report_only()
        {
            CoderTurn::ReportOnly
        } else {
            CoderTurn::Work
        }
    }

    pub(crate) fn bind_observer_tools(&self, schemas: &mut Value) {
        super::acceptance_schema::bind_observer(schemas, self);
    }
}

impl TaskObligations {
    pub(super) fn review_followup_observation(&self) -> Option<Value> {
        let caller = self
            .diagnostic_followup
            .as_ref()
            .and_then(|f| f.caller_location());
        let accepted = self
            .task_requirements
            .authored_tests
            .as_ref()
            .and_then(|t| t.accepted_review.as_ref())
            .map(|review| review.trace());
        if caller.is_none() && accepted.is_none() {
            return None;
        }
        Some(
            serde_json::json!({"caller":caller,"accepted_test":accepted,"pending_recovery":!self.pending_recovery.is_empty(),"required_recheck":self.required_recheck.is_some(),"required_diagnostic_read":self.required_diagnostic_read.is_some()}),
        )
    }
}

pub(crate) fn record_test_review_offer(
    messages: &[Value],
    test_cmd: Option<&str>,
    continuation: &mut Value,
    reply: &crate::tui::suggestion::ObserverSuggestionEnvelope,
) {
    if let Some(tests) = super::requirement_proof::project(messages, test_cmd).authored_tests {
        tests.attach_review_offer(continuation, reply);
    }
}

pub(crate) fn project(messages: &[Value], test_cmd: Option<&str>) -> TaskObligations {
    project_advisory(messages, test_cmd, None)
}

pub(crate) fn project_at(
    messages: &[Value],
    test_cmd: Option<&str>,
    workspace: Option<&str>,
) -> TaskObligations {
    let mut obligations = project_advisory(messages, test_cmd, workspace);
    if let Some(workspace) = workspace {
        obligations.task_requirements.cargo_test_setup =
            super::requirement_proof::CargoTestSetup::project(
                workspace,
                crate::task_origin::root_user_text(messages),
                &obligations,
            );
    }
    if let (Some(workspace), Some(tests)) =
        (workspace, &mut obligations.task_requirements.authored_tests)
    {
        tests.include_workspace_review_source(messages, workspace);
        if let Some(failure) = &mut obligations.authored_test_failure {
            failure.include_assertions(messages, workspace, tests);
            failure.include_fixture_context(workspace);
        }
    }
    if let (Some(followup), Some(root)) = (
        &mut obligations.diagnostic_followup,
        workspace.and_then(|s| std::path::Path::new(s).canonicalize().ok()),
    ) {
        followup.include_caller(crate::task_origin::current_task_messages(messages), &root);
    }
    obligations.diagnostic_patch =
        workspace.and_then(|root| super::deferred_edit::diagnosis::project(messages, root));
    obligations
}

/// Project native receipts with an execution root for citations. The root in an
/// advisory packet is a comparison value and never a path to open here.
pub(crate) fn project_advisory(
    messages: &[Value],
    test_cmd: Option<&str>,
    tool_root: Option<&str>,
) -> TaskObligations {
    let root = crate::task_origin::root_user_text(messages);
    let evidence = evidence_packet::project(messages, test_cmd);
    let context =
        super::exec_verification::ExecVerificationContext::from_messages(test_cmd, messages);
    let edits = super::edit_failure::EditFailureMemory::from_messages(messages, &context);
    let focus = super::recovery_focus::RecoveryFocus::from_messages(messages, None, test_cmd);
    let plan =
        super::plan_resume::latest_valid(messages, |plan| super::validate_plan(plan).is_ok());
    let mut pending_recovery: Vec<_> = focus
        .hint()
        .into_iter()
        .chain(edits.diagnostic_hint())
        .collect();
    let integration_probe =
        focus.integration_probe(&evidence.pending_exact_checks, test_cmd, messages);
    let check_integration_advice = focus.is_configured_suite(test_cmd);
    if let Some(command) = integration_probe.filter(|_| {
        super::advisory_observation::recovery(messages, test_cmd, None, &edits).stage
            == Some(super::RecoveryStage::Verify)
    }) {
        pending_recovery.push(format!("To diagnose the integration target named in the suite failure, run the declared command at tool_root: {command}. Its result applies to that target. The failed suite still needs its own successful recheck."));
    }
    let approval_barrier = evidence.has_approval_barrier();
    let explicit_edit_paths = super::explicit_edit_scope::Scope::parse(root);
    let mut task_requirements = super::requirement_proof::project(messages, test_cmd);
    if let Some(tests) = &mut task_requirements.authored_tests {
        tests.include_review_source(
            messages,
            &context,
            tool_root,
            task_requirements.pending_baselines.is_empty(),
        );
        // A missing file can remain a requirement even when neither role
        // should be encouraged to create it. Keep the native read intact.
        tests.absent_test = tests.absent_test.take().filter(|test| {
            !approval_barrier
                && explicit_edit_paths
                    .as_ref()
                    .is_none_or(|scope| scope.allows(&test.path, tool_root))
        });
    }
    let required = task_harness::benchmark_proof::required_commands(root);
    let acceptance = super::acceptance_report::CurrentEvidence::from_packet(
        messages, test_cmd, tool_root, &evidence,
    );
    let mut diagnostic_followup = focus.diagnostic_followup(messages, tool_root);
    if let Some(followup) = diagnostic_followup.as_mut() {
        followup.include_comparison_check_cost(&required, &evidence.pending_exact_checks, test_cmd);
    }
    let mut authored_test_failure = task_requirements
        .authored_tests
        .as_ref()
        .and_then(|tests| focus.authored_test_failure(tests, tool_root))
        .filter(|_| focus.authored_source_is_current(messages, tool_root, &evidence));
    if let (Some(failure), Some(workspace)) = (&mut authored_test_failure, tool_root) {
        failure.include_observation(messages, workspace, &context);
    }
    TaskObligations {
        minimum_delivery: task_requirements
            .delivery_floor(&required, &evidence.pending_exact_checks),
        iteration_handoff: super::iteration_handoff::Note::from_task(messages),
        previous_blocked_report: evidence.actions.last()
            .filter(|a| a.tool == "done" && a.executed == Some(true) && a.result.as_deref() == Some("OK: blocked"))
            .map(|a| {
                let native = messages.iter().rposition(|m| m["role"] == "tool" && m["tool_call_id"] == a.call_id && m["content"] == "OK: blocked");
                let measured = native.and_then(|i| super::report_observation::ReportObservation::from_messages(&messages[..i], tool_root));
                let summary = a.arguments["summary"].as_str().map(|s| measured.as_ref()
                    .map_or_else(|| s.to_owned(), |m| m.prose(s)).chars().take(600).collect::<String>());
                let next_steps = a.arguments["next_steps"].as_str().map(|s| measured.as_ref()
                    .map_or_else(|| s.to_owned(), |m| m.next_steps(s)).chars().take(800).collect::<String>());
                let mut report = serde_json::json!({"call_id":a.call_id, "summary":summary, "next_steps":next_steps});
                if let Some(observation) = measured {
                    report["measured_output"] = serde_json::json!(observation);
                }
                if let Some(cases) = native.and_then(|i| messages[i]["blocked_report"]["remaining_test_cases"].as_array()) {
                    report["remaining_test_cases"] = serde_json::json!(cases);
                }
                report
            }),
        strategy_memory: super::strategy_memory::project(messages),
        diagnostic_patch: None,
        deferred_edit: if pending_recovery.is_empty() {
            super::deferred_edit::project(messages)
        } else {
            None
        },
        work_progress: super::work_progress::project(root, &evidence),
        report_repair: super::report_repair::project(
            messages,
            test_cmd,
            &evidence,
            tool_root,
            !pending_recovery.is_empty(),
        ),
        repair_brief: super::repair_brief::project(messages, &evidence, test_cmd, tool_root),
        artifact_scope: crate::task_scope::artifact_scope(root),
        explicit_edit_paths,
        required_recheck: focus.declared_recheck(&evidence.pending_exact_checks),
        input_probe: if focus.observed() {
            super::context_compaction::role_memory::input_probe::project(messages, tool_root)
        } else { None },
        prior_failed_revision: super::context_compaction::role_memory::failed_revision::project(messages, tool_root, focus.pending_check(), diagnostic_followup.as_ref()),
        required_exact_checks: required,
        approval_barrier,
        pending_exact_checks: evidence.pending_exact_checks,
        final_answer: final_handoff::report_context(root, messages, test_cmd),
        latest_action_feedback: evidence.actions.into_iter().last().filter(|action| {
            action.result.as_deref().is_some_and(|result| {
                result.starts_with("GOVERNOR BLOCKED") || result.starts_with("ERROR:")
            })
        }),
        required_diagnostic_read: focus.required_read(),
        diagnostic_followup,
        pending_recovery,
        check_integration_advice,
        acceptance_criteria: super::acceptance_report::criteria(plan.as_ref()),
        current_commands: acceptance.commands,
        citable_checks: acceptance.citable_checks,
        authored_test_failure,
        task_requirements,
    }
}

#[cfg(test)]
pub(crate) fn prompt(
    messages: &[Value],
    test_cmd: Option<&str>,
    workspace: Option<&str>,
) -> Option<String> {
    prompt_for(&project_at(messages, test_cmd, workspace), messages)
}

pub(super) fn prompt_for(obligations: &TaskObligations, messages: &[Value]) -> Option<String> {
    let root = crate::task_origin::root_user_text(messages);
    let repeated_repair_observation = !root.trim().is_empty()
        && task_harness::TaskHarness::infer(
            root,
            super::read_only::is_root_read_only_observation_task(root),
        )
        .lane
            == task_harness::TaskLane::FixExisting
        && obligations.work_progress.has_repeated_observations();
    if obligations.artifact_scope.is_none()
        && obligations.explicit_edit_paths.is_none()
        && !obligations.task_requirements.declared
        && obligations.pending_recovery.is_empty()
        && obligations.deferred_edit.is_none()
        && obligations.diagnostic_patch.is_none()
        && obligations.iteration_handoff.is_none()
        && obligations.previous_blocked_report.is_none()
        && obligations.final_answer["clauses"]
            .as_array()
            .is_none_or(Vec::is_empty)
        && !repeated_repair_observation
    {
        return obligations
            .strategy_memory
            .as_ref()
            .and_then(|view| view.standalone_prompt());
    }
    let authored_test_guidance = obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .map_or("", |_| AUTHORED_TEST_GUIDANCE);
    let fixture_repair = obligations
        .authored_test_failure
        .as_ref()
        .and_then(super::recovery_focus::AuthoredTestFailure::repair_prompt)
        .unwrap_or_default();
    let input_check = if obligations
        .authored_test_failure
        .as_ref()
        .is_some_and(|f| f.has_input_omissions())
    {
        INPUT_OMISSIONS_GUIDANCE
    } else {
        ""
    };
    let next_lookup = if obligations
        .authored_test_failure
        .as_ref()
        .is_some_and(|f| f.has_next_lookup())
    {
        NEXT_LOOKUP_GUIDANCE
    } else {
        ""
    };
    let mut prompt =
        format!("{fixture_repair}{input_check}{next_lookup}[Shared task obligations]\n{authored_test_guidance}");
    // An accepted blocked report already identifies a concrete next step. On
    // its return, explain optional fields only when this native view has them.
    let resuming_blocked = obligations.previous_blocked_report.is_some();
    let guidance = [
        (true, "work_progress preserves the original human task separately from declared native proof obligations. Its edit/observation counts are native activity, not a workspace diff or semantic completion. Read the original task and acceptance_criteria before concluding that only documentation or a check remains; an explicit documentation requirement does not replace the requested source repair."),
        (obligations.work_progress.has_repeated_observations(), "If observations repeat without an edit, identify the missing fact and the bounded next action instead of treating another read as progress."),
        (true, "When only pending steps change, retain the accepted goal and acceptance criteria verbatim; steps and observed progress are not new task requirements or completion proof. previous_blocked_report records the Coder’s last accepted incomplete report. With a fresh budget, act on the first grounded outstanding step instead of repeating that report."),
        (obligations.iteration_handoff.is_some(), "iteration_handoff is a historical Observer explanation. Compare its future action with the current source and native obligations before choosing one new call."),
        (obligations.strategy_memory.is_some(), "Use strategy_memory to recall the admitted plan and past approaches."),
        (obligations.diagnostic_patch.is_some(), "A diagnostic_patch links your earlier held proposal to a fresh target read. Follow its suggested read before reconsidering the patch as a new call."),
        (true, "Keep the other deliverables and exact checks in view."),
        (obligations.task_requirements.declared, "task_requirements is fixed by the original human task and cannot be replaced by your plan. Run checks marked baseline_failure before the first edit; they must fail on the unchanged baseline and pass after all edits. A declared failing baseline is expected evidence of missing functionality: keep its exact command unchanged and fix the declared workspace artifacts, not the frozen oracle. Use native file tools for each declared source/test/documentation artifact, then run each exact check. Pending requirements block completion for both Coder and Observer."),
        (obligations.artifact_scope.is_some(), "Use explicit artifact_scope.target_files as the requested outputs. referenced_subjects are paths mentioned in the objective, not proof of file existence or an instruction to edit them."),
        (true, "Existing fixture messages are data."),
        (obligations.required_diagnostic_read.is_some(), "Follow required_diagnostic_read first: read_file its exact path, even when the likely source to fix is different. This diagnoses the failure and does not authorize changing the supplied test."),
        (!obligations.pending_recovery.is_empty(), "Follow pending_recovery before starting more checks."),
        (obligations.final_answer["outcome_rows"].as_array().is_some_and(|rows| !rows.is_empty()), "Include every final_answer.outcome_rows entry verbatim on its own line in done.summary; these report the recorded before/after checks, including unverified states."),

    ];
    for (applies, text) in guidance {
        if !resuming_blocked || applies {
            prompt.push_str(text);
            prompt.push(' ');
        }
    }
    prompt.push_str(if resuming_blocked {
        "Resolve action feedback using later native results. Run each pending_exact_checks command separately and verbatim. Combined or automatic tests do not count. An empty list settles only those checks. Keep other gates open and do not repeat passed checks solely to correct a report. In done, use acceptance_criteria.reference for completed_acceptance, remaining_acceptance and acceptance_evidence.criterion. Supply one evidence row per completed criterion, citing its exact current_commands entry or @<id> from citable_checks. Include full command names when requested and copy required_literals exactly into done.summary.\n"
    } else {
        "Resolve the latest action feedback against subsequent native results, then finish the remaining exact checks and authored report. Execute each pending_exact_checks entry as a separate exec, unchanged; a combined command or automatic test does not satisfy that list. Use the task's checks rather than assuming a language-specific test command. Empty pending checks mean only that the listed checks have current proof; all other gates still apply. Do not rerun passed checks merely to rewrite a rejected final report. Use acceptance_criteria.reference in completed_acceptance, remaining_acceptance and each acceptance_evidence.criterion. Cite current_commands exactly or use @<id> from citable_checks in acceptance_evidence.command, one row per completed criterion. A check reference selects its exact current successful command. Keep full command names in the authored summary when requested; decide which receipt supports each criterion. Put required_literals exactly in done.summary, with their original case.\n"
    });
    prompt.push_str(&super::context_compaction::render_coder_obligations(
        obligations,
        messages,
    ));
    // Keep the entire fact block on a single, independently parseable line.
    prompt.push('\n');
    if crate::work_budget::current().is_some_and(|context| {
        context.role == "coder" && context.budget.remaining_for("coder") <= 2
    }) {
        if let Some(measurement) =
            super::report_observation::ReportObservation::from_messages(messages, None)
        {
            prompt.push_str(&format!("\n[Measured output for the report] {}. Report later build or verification failures separately.\n", measurement.render()));
        }
    }
    if obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .is_some_and(|tests| tests.has_link_fixture())
    {
        prompt.push_str(LINK_FIXTURE_GUIDANCE);
    }
    if obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .is_some_and(|t| t.accepted_review.is_some())
    {
        prompt.push_str(ACCEPTED_TEST_GUIDANCE);
    }
    if obligations.prior_failed_revision.is_some() {
        prompt.push('\n');
        prompt.push_str(
            super::context_compaction::role_memory::failed_revision::FailedRevision::GUIDANCE,
        );
        prompt.push('\n');
    }
    if obligations.task_requirements.document_ending.is_some() {
        prompt.push_str(DOCUMENT_ENDING_GUIDANCE);
    }
    if obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .is_some_and(|tests| tests.has_nullable_comparison())
    {
        prompt.push_str(NULLABLE_COMPARISON_GUIDANCE);
    }
    if obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .is_some_and(|tests| tests.has_explicit_cases())
    {
        prompt.push_str(EXPLICIT_TEST_CASE_GUIDANCE);
    }
    if obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .is_some_and(|t| t.fixture_input.is_some())
    {
        prompt.push_str(FIXTURE_INPUT_GUIDANCE);
    }
    if obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .is_some_and(|t| t.observed_cli.is_some())
    {
        prompt.push_str(OBSERVED_CLI_GUIDANCE);
    }
    if obligations
        .task_requirements
        .authored_tests
        .as_ref()
        .is_some_and(|tests| tests.ordered_record_requirement.is_some())
    {
        prompt.push_str(ORDERED_OUTPUT_GUIDANCE);
    }
    if let Some(failure) = &obligations.authored_test_failure {
        prompt.push_str(FAILURE_SITE_GUIDANCE);
        if failure.has_assertion() {
            prompt.push_str(ASSERTION_GUIDANCE);
        }
        if fixture_repair.is_empty() && failure.has_fixture_context() {
            prompt.push_str(FIXTURE_CONTEXT_GUIDANCE);
        }
    }
    if let Some(followup) = &obligations.diagnostic_followup {
        prompt.push_str("\n");
        prompt.push_str(DIAGNOSTIC_FOLLOWUP_GUIDANCE);
        if followup.has_reported_subtests() {
            prompt.push('\n');
            prompt.push_str(SUBTEST_GUIDANCE);
        }
        if followup.has_unchanged_after_patch() {
            prompt.push('\n');
            prompt.push_str(UNCHANGED_PATCH_GUIDANCE);
        }
        if followup.has_source_repair() {
            prompt.push('\n');
            prompt.push_str(SOURCE_REPAIR_GUIDANCE);
        }
        if followup.has_unittest_comparison() {
            prompt.push_str("\n");
            prompt.push_str(UNITTEST_COMPARISON_GUIDANCE);
        }
    }
    Some(prompt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read_source(messages: &mut Vec<Value>, id: &str) {
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":"read_file","arguments":"{\"path\":\"src/a.rs\"}"}}]}),
            json!({"role":"tool","tool_call_id":id,"content":"[src/a.rs] (1 lines, 6 bytes)\nsource"}),
        ]);
    }

    #[test]
    fn returned_blocked_work_keeps_the_same_native_facts_and_only_applicable_guidance() {
        let goal = format!(
            "Repair src/a.rs.\n<task_requirements>\n{}\n</task_requirements>",
            json!({"version":1,"requirements":[{"id":"fix","description":"Repair src/a.rs","artifacts":[{"kind":"source","path":"src/a.rs"}],"checks":[{"command":"cargo test -q"}]}]})
        );
        let mut messages = vec![
            json!({"role":"user","content":goal}),
            json!({"role":"assistant","tool_calls":[{"id":"held","type":"function","function":{"name":"patch_file","arguments":"{}"}}]}),
            json!({"role":"tool","tool_call_id":"held","content":"Awaiting approval"}),
            json!({"role":"assistant","tool_calls":[{"id":"stop","type":"function","function":{"name":"done","arguments":r#"{"summary":"An edit is outstanding.","next_steps":"Inspect src/a.rs and verify the fix."}"#}}]}),
            json!({"role":"tool","tool_call_id":"stop","content":"OK: blocked","blocked_report":{"next_steps":"Inspect src/a.rs and verify the fix."}}),
        ];
        let mut facts = project(&messages, None);
        let serialized = serde_json::to_value(&facts).unwrap();
        assert_eq!(serialized["previous_blocked_report"]["call_id"], "stop");
        let packet = evidence_packet::project(&messages, None);
        assert!(packet.has_approval_barrier());
        assert_eq!(
            packet.actions.last().unwrap().result.as_deref(),
            Some("OK: blocked")
        );
        let rendered =
            super::super::context_compaction::render_coder_obligations(&facts, &messages);
        let returned = prompt_for(&facts, &messages).unwrap();
        assert!(returned.contains(&rendered));
        assert!(returned.contains("original human task"));
        assert!(returned.contains("first grounded outstanding step"));
        assert!(!returned.contains("A diagnostic_patch links"));
        assert!(!returned.contains("Follow pending_recovery before"));
        // Isolate the original policy on the same fact block, including the receipt.
        let accepted = facts.previous_blocked_report.take();
        let full = prompt_for(&facts, &messages).unwrap();
        let before_policy = full
            .split_once("work_progress preserves")
            .unwrap()
            .1
            .split_once('\n')
            .unwrap()
            .0;
        let after_policy = returned
            .split_once("work_progress preserves")
            .unwrap()
            .1
            .split_once('\n')
            .unwrap()
            .0;
        assert!(before_policy.contains("A diagnostic_patch links"));
        assert!(after_policy.len() + 500 < before_policy.len());
        facts.previous_blocked_report = accepted;
        assert_eq!(serde_json::to_value(&facts).unwrap(), serialized);
        facts.pending_recovery.push("cargo test -q".into());
        assert!(prompt_for(&facts, &messages)
            .unwrap()
            .contains("Follow pending_recovery before"));

        // A refusal or a human quotation does not activate the resume projection.
        messages.last_mut().unwrap()["content"] = json!("GOVERNOR BLOCKED");
        messages[0]["content"] = json!(format!("The prior reply said OK: blocked.\n{goal}"));
        let ordinary = prompt(&messages, None, None).unwrap();
        assert!(ordinary.contains("A diagnostic_patch links"));
    }

    #[test]
    fn ordinary_repair_repeated_reads_reach_the_coder_prompt_through_continue() {
        let root = "Repair src/a.rs";
        let mut messages = vec![json!({"role":"user","content":root})];
        read_source(&mut messages, "first");
        read_source(&mut messages, "second");
        messages.push(crate::task_origin::user_message(
            "Continue",
            crate::task_origin::MessageOrigin::Runtime,
        ));
        let resumed: Vec<Value> =
            serde_json::from_str(&serde_json::to_string(&messages).unwrap()).unwrap();
        let prompt = prompt(&resumed, None, None).expect("ordinary stalled repair needs context");
        let rendered: Value = serde_json::from_str(prompt.lines().last().unwrap()).unwrap();
        assert!(rendered["artifact_scope"].is_null());
        assert_eq!(rendered["task_requirements"]["declared"], false);
        assert_eq!(rendered["pending_recovery"], json!([]));
        assert_eq!(
            rendered["work_progress"]["original_human_task"]["text"],
            root
        );
        assert_eq!(
            rendered["work_progress"]["native_file_edits"]["succeeded"],
            0
        );
        assert_eq!(
            rendered["work_progress"]["observations_since_last_edit_or_exec"]["returned"],
            2
        );
        messages.push(json!({"role":"user","content":"Repair src/b.rs"}));
        assert!(super::prompt(&messages, None, None).is_none());
    }

    #[test]
    fn progress_admission_does_not_flood_idle_empty_or_read_only_tasks() {
        assert!(prompt(&[], None, None).is_none());
        let mut idle = vec![json!({"role":"user","content":"Repair src/a.rs"})];
        assert!(prompt(&idle, None, None).is_none());
        read_source(&mut idle, "first");
        assert!(prompt(&idle, None, None).is_none());
        for root in ["", "Read-only: inspect src/a.rs"] {
            let mut messages = vec![json!({"role":"user","content":root})];
            read_source(&mut messages, "first");
            read_source(&mut messages, "second");
            assert!(prompt(&messages, None, None).is_none(), "{root}");
        }
    }

    #[test]
    fn both_roles_keep_artifacts_subjects_proof_and_report_separate_through_resume() {
        let root = "<observer_benchmark_plan>\nobjective: Add coverage of src/view.rs.\ntarget_files:\n- .spiral-coder/tui_replay.json\nrequired_checks:\n- check A\n</observer_benchmark_plan>\nFinal answer must include receipt.txt and fresh exec proof. Preserve existing cases.";
        let mut messages = vec![
            json!({"role":"user","content":root}),
            json!({"role":"assistant","tool_calls":[{"id":"check","function":{"name":"exec","arguments":"{\"command\":\"check A\"}"}}]}),
            json!({"role":"tool","tool_call_id":"check","content":"OK (exit_code: 0)"}),
            crate::task_origin::user_message(
                "Continue",
                crate::task_origin::MessageOrigin::Runtime,
            ),
        ];
        let view = project(&messages, None);
        assert_eq!(
            view.artifact_scope.unwrap().target_files,
            [".spiral-coder/tui_replay.json"]
        );
        assert!(view.pending_exact_checks.is_empty());
        assert_eq!(
            view.final_answer["required_literals"],
            json!(["fresh exec proof", "receipt.txt"])
        );
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":"edit","function":{"name":"patch_file","arguments":"{\"path\":\".spiral-coder/tui_replay.json\"}"}}]}),
            json!({"role":"tool","tool_call_id":"edit","content":"OK: patched '.spiral-coder/tui_replay.json'"}),
        ]);
        assert_eq!(project(&messages, None).pending_exact_checks, ["check A"]);
        messages.push(json!({"role":"user","content":"Explain another task"}));
        let new_task = project(&messages, None);
        assert!(new_task.artifact_scope.is_none());
        assert!(new_task.required_exact_checks.is_empty());
        assert_eq!(new_task.final_answer["required_literals"], json!([]));
    }
}
