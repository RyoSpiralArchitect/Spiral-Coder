//! Recovery phases preserve the distinction between edits and their automatic tests.
use super::*;
use crate::execution_evidence::{auto_test_outcome, AutoTestOutcome};

pub(super) const AUTO_TEST_FAILURE_HINT: &str = "Recovery stage=diagnose: the edit succeeded but its automatic test failed. Read the reported failing file or diagnostic evidence, then repair it. Do not rerun the known failing check merely to enter recovery.";

#[derive(Debug, Default)]
pub(super) struct RecoveryGovernor {
    pub(super) stage: Option<RecoveryStage>,
    pub(super) required_verification: VerificationLevel,
    pub(super) focus: super::recovery_focus::RecoveryFocus,
}

impl RecoveryGovernor {
    fn pending_stage(&self) -> RecoveryStage {
        if self.focus.repaired() {
            RecoveryStage::Verify
        } else if self.focus.observed() {
            RecoveryStage::Fix
        } else {
            RecoveryStage::Diagnose
        }
    }

    /// Learned progress pressure cannot supersede an outstanding diagnosis.
    /// Persisted policies are retained for later use.
    pub(super) fn allows_progress_pressure(&self) -> bool {
        self.stage != Some(RecoveryStage::Diagnose)
    }

    pub(super) fn restore_focus(
        &mut self,
        messages: &[serde_json::Value],
        root: Option<&str>,
        check: Option<&str>,
    ) {
        self.focus = super::recovery_focus::RecoveryFocus::from_messages(messages, root, check);
        if self.focus.is_configured_suite(check)
            && super::recovery_focus::latest_read_needs_diagnosis(messages, root, check)
        {
            self.stage = Some(RecoveryStage::Diagnose);
        }
        if let Some((stage, _)) = self.focus.restored_edit_diagnosis(messages, root, check) {
            self.stage = Some(stage);
        } else if self.focus.is_pending()
            && (self.stage != Some(RecoveryStage::Diagnose)
                || self.focus.progress_survives(messages, root, check))
        {
            self.stage = Some(self.pending_stage());
        }
    }

    /// Seed edit recovery across a role handoff. restore_focus then reconciles
    /// diagnosis against correlated failures before advancing a generic stage.
    pub(super) fn restore_pending_edits(&mut self, edits: &EditFailureMemory) {
        if self.stage.is_none() && edits.count() > 0 {
            self.stage = Some(if edits.target_was_read() {
                RecoveryStage::Fix
            } else {
                RecoveryStage::Diagnose
            });
        }
    }

    pub(super) fn on_successful_edit(
        &mut self,
        automatic_test: AutoTestOutcome,
        configured_level: Option<VerificationLevel>,
    ) {
        match automatic_test {
            AutoTestOutcome::Failed => self.stage = Some(RecoveryStage::Diagnose),
            AutoTestOutcome::Passed => self.on_fix_result(true, configured_level),
            AutoTestOutcome::NotRun => self.on_fix_result(true, None),
        }
    }

    pub(super) fn stage_label(&self) -> &'static str {
        match self.stage {
            None => "none",
            Some(RecoveryStage::Diagnose) => "diagnose",
            Some(RecoveryStage::Fix) => "fix",
            Some(RecoveryStage::Verify) => "verify",
        }
    }

    pub(super) fn in_recovery(&self) -> bool {
        self.stage.is_some()
    }

    pub(super) fn restore_from_session(
        mem: &FailureMemory,
        messages: &[serde_json::Value],
        required_verification: VerificationLevel,
    ) -> Self {
        let mut g = RecoveryGovernor {
            stage: None,
            required_verification,
            ..Default::default()
        };
        if mem.consecutive_failures > 0 || last_tool_looks_failed(messages) {
            g.stage = Some(RecoveryStage::Diagnose);
        }
        g
    }

    #[cfg(test)]
    pub(super) fn maybe_block_tool(
        &self,
        tc: &ToolCallData,
        test_cmd: Option<&str>,
        task_harness: TaskHarness,
        allow_existing_followup_verify: bool,
    ) -> Option<String> {
        self.block_workspace_tool(
            tc,
            test_cmd,
            task_harness,
            allow_existing_followup_verify,
            &Default::default(),
        )
    }

    pub(super) fn block_workspace_tool(
        &self,
        tc: &ToolCallData,
        test_cmd: Option<&str>,
        task_harness: TaskHarness,
        allow_existing_followup_verify: bool,
        workspace: &super::recovery_focus::RecoveryWorkspace<'_>,
    ) -> Option<String> {
        let Some(stage) = self.stage else {
            return None;
        };
        let name = tc.name.as_str();

        // Note: `done` is handled earlier in the main loop.
        match stage {
            RecoveryStage::Diagnose => {
                if is_diagnostic_tool_name(name) {
                    return None;
                }
                if name == "exec" {
                    let cmd =
                        parse_exec_command_from_args(tc.arguments.as_str()).unwrap_or_default();
                    if is_diagnostic_command(cmd.as_str()) {
                        return None;
                    }
                }
                if self.focus.requires_read() {
                    return self
                        .focus
                        .hint()
                        .map(|hint| format!("[Recovery Gate] stage=diagnose\n{hint}"));
                }
                if allows_artifact_creation_during_diagnose(task_harness, tc) {
                    return None;
                }
                Some(format!(
                    "[Recovery Gate] stage=diagnose\n\
You are in recovery mode. Do NOT start new work yet.\n\
Required now: inspect the reported error and read its relevant file or diagnostic evidence. Use directory or repository diagnostics only if the failure concerns location or repository state. Do not repeat the failing check until its cause has been investigated."
                ))
            }
            RecoveryStage::Fix => None, // allow edits/commands to fix
            RecoveryStage::Verify => {
                if self.focus.is_pending() {
                    if name == "read_file"
                        || (name == "exec"
                            && parse_exec_command_from_args(&tc.arguments)
                                .is_some_and(|command| self.focus.check_matches(&command)))
                        || workspace.allows_probe(&self.focus, tc, test_cmd)
                    {
                        return None;
                    }
                    return self
                        .focus
                        .hint()
                        .map(|hint| format!("[Recovery Gate] stage=verify\n{hint}"));
                }
                if allows_artifact_creation_during_verify(task_harness, tc)
                    || allow_existing_followup_verify
                {
                    return None;
                }
                if name == "exec" {
                    let cmd =
                        parse_exec_command_from_args(tc.arguments.as_str()).unwrap_or_default();
                    let verify_level = classify_verify_level(cmd.as_str(), test_cmd);
                    if verify_level
                        .map(|level| level.satisfies(self.required_verification))
                        .unwrap_or(false)
                    {
                        return None;
                    }
                }
                Some(format!(
                    "[Recovery Gate] stage=verify\n\
You already applied a fix. Verify before continuing.\n\
Required now: {}",
                    verification_requirement_hint(self.required_verification, test_cmd)
                ))
            }
        }
    }

    pub(super) fn on_evidence_rejection(
        &mut self,
        call: &ToolCallData,
        messages: &[serde_json::Value],
        root: Option<&str>,
    ) -> String {
        if self.stage == Some(RecoveryStage::Fix)
            && self.focus.latest_read_supports_edit(call, messages, root)
        {
            return "\n\nThe latest native read supports this edit target. Keep the repair phase and correct the <evidence> fields before retrying the edit. The failed check remains due.".into();
        }
        self.stage = Some(RecoveryStage::Diagnose);
        self.target_read_hint(call, crate::task_origin::root_user_text(messages), root)
            .unwrap_or_default()
    }

    pub(super) fn target_read_hint(
        &self,
        call: &ToolCallData,
        task: &str,
        root: Option<&str>,
    ) -> Option<String> {
        if self.stage != Some(RecoveryStage::Diagnose) || !self.focus.observed() {
            return None;
        }
        let args = super::deferred_edit::diagnosis::evidence_read(call, task, root?)?;
        Some(format!("\n\nThe failure location has been read. Your proposed patch currently has one matching source block. Inspect it with read_file using {args}. Use the returned source to correct the evidence for a new edit, then rerun the failed check."))
    }

    /// An edit's own target may have been diagnosed while an older file read
    /// still holds the gate. Name one existing target the Coder can read now.
    pub(super) fn unresolved_read_hint(
        &self,
        messages: &[serde_json::Value],
        root: Option<&str>,
        check: Option<&str>,
    ) -> Option<String> {
        if self.stage != Some(RecoveryStage::Diagnose) || self.focus.requires_read() {
            return None;
        }
        let root = root?;
        let (RecoveryStage::Diagnose, failed_reads) =
            self.focus
                .restored_edit_diagnosis(messages, Some(root), check)?
        else {
            return None;
        };
        let path = failed_reads.into_iter().find(|p| {
            crate::file_tools::resolve_safe_path(p, Some(root)).is_ok_and(|file| file.is_file())
        })?;
        let args = serde_json::json!({"path":path,"start_line":1,"end_line":40});
        Some(format!("\n\nAn earlier read of this file failed and has no successful read since. Inspect it with read_file using {args}. Then retry the pending edit once its diagnosis is complete."))
    }

    pub(super) fn on_diagnostic_result(&mut self, ok: bool) {
        if !self.in_recovery() && !ok {
            self.stage = Some(RecoveryStage::Diagnose);
            return;
        }
        if !ok {
            self.stage = Some(RecoveryStage::Diagnose);
            return;
        }
        if self.stage == Some(RecoveryStage::Diagnose) && !self.focus.requires_read() {
            self.stage = Some(RecoveryStage::Fix);
        }
    }

    pub(super) fn on_fix_result(&mut self, ok: bool, verified_level: Option<VerificationLevel>) {
        if !self.in_recovery() && !ok {
            self.stage = Some(RecoveryStage::Diagnose);
            return;
        }
        if !ok {
            self.stage = Some(RecoveryStage::Diagnose);
            return;
        }
        if !self.focus.is_pending()
            && verified_level
                .map(|level| level.satisfies(self.required_verification))
                .unwrap_or(false)
        {
            self.stage = None;
            return;
        }
        if self.focus.is_pending() {
            self.stage = Some(self.pending_stage());
            return;
        }
        match self.stage {
            Some(RecoveryStage::Diagnose) | Some(RecoveryStage::Fix) => {
                self.stage = Some(RecoveryStage::Verify);
            }
            _ => {}
        }
    }

    pub(super) fn on_exec_result(
        &mut self,
        kind: ExecKind,
        verify_level: Option<VerificationLevel>,
        ok: bool,
    ) {
        if !ok {
            self.stage = Some(RecoveryStage::Diagnose);
            return;
        }
        if kind == ExecKind::Verify
            && !self.focus.is_pending()
            && verify_level
                .map(|level| level.satisfies(self.required_verification))
                .unwrap_or(false)
        {
            // A successful verification ends recovery regardless of the current stage.
            self.stage = None;
            return;
        }
        if kind == ExecKind::Verify && self.focus.is_pending() {
            // A different check passing neither repairs nor re-opens the pending
            // failure. A focus with no exact location left to read never becomes
            // `observed`, so keep a diagnosis already made for it instead of
            // demanding a new one after every unrelated pass.
            let pending = self.pending_stage();
            let keep_diagnosis = self.stage == Some(RecoveryStage::Fix)
                && pending == RecoveryStage::Diagnose
                && !self.focus.requires_read();
            self.stage = Some(if keep_diagnosis {
                RecoveryStage::Fix
            } else {
                pending
            });
            return;
        }
        match (self.stage, kind) {
            (Some(RecoveryStage::Diagnose), ExecKind::Diagnostic)
                if !self.focus.requires_read() =>
            {
                self.stage = Some(RecoveryStage::Fix);
            }
            (Some(RecoveryStage::Fix), ExecKind::Action) => {
                self.stage = Some(RecoveryStage::Verify);
            }
            _ => {}
        }
    }
}

fn last_tool_looks_failed(messages: &[serde_json::Value]) -> bool {
    let messages = crate::task_origin::current_task_messages(messages);
    let Some(last_tool) = messages.iter().rev().find(|m| {
        m["role"].as_str() == Some("tool")
            && crate::execution_evidence::exec_may_have_run(m["content"].as_str().unwrap_or(""))
    }) else {
        return false;
    };
    let content = last_tool
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if let Some(id) = last_tool["tool_call_id"].as_str() {
        let name = messages
            .iter()
            .rev()
            .filter(|msg| msg["role"] == "assistant")
            .flat_map(|msg| msg["tool_calls"].as_array().into_iter().flatten())
            .find(|call| call["id"].as_str() == Some(id))
            .and_then(|call| call["function"]["name"].as_str());
        if let Some(name) =
            name.filter(|name| crate::execution_evidence::file_edit_succeeded(name, content))
        {
            return auto_test_outcome(name, content) == AutoTestOutcome::Failed;
        }
    }
    let low = content.to_ascii_lowercase();
    low.contains("failed (exit_code:") || low.contains("[result_file_err]")
}

#[cfg(test)]
mod refusal_tests {
    use super::*;

    fn exchange(messages: &mut Vec<serde_json::Value>, tool: &str, result: &str) {
        let id = format!("call-{}", messages.len());
        messages.push(json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":tool,"arguments":"{\"command\":\"cargo test\",\"path\":\"src/lib.rs\"}"}}]}));
        messages.push(json!({"role":"tool","tool_call_id":id,"content":result}));
    }

    #[test]
    fn refusals_do_not_create_execution_failure_or_erase_an_earlier_failure() {
        for refusal in [
            "GOVERNOR BLOCKED\n[Evaluator Loop]\nRequired now: patch_file\narguments: FAILED (exit_code: 7)",
            "REJECTED BY USER\nFAILED (exit_code: 7)",
        ] {
            for (tool, result, failed) in [
                ("read_file", "[src/lib.rs] (1 lines, 5 bytes)\nready", false),
                ("exec", "OK (exit_code: 0)\nstdout:\nREJECTED BY USER", false),
                ("exec", "FAILED (exit_code: 1)\nstderr:\nGOVERNOR BLOCKED", true),
                ("patch_file", "OK: patched 'src/lib.rs'\n[auto-test] ✗ FAILED (exit 1)", true),
            ] {
                let mut messages = Vec::new();
                exchange(&mut messages, tool, result);
                exchange(&mut messages, "exec", refusal);
                let mem = FailureMemory::from_recent_messages(&messages, None);
                assert_eq!(mem.consecutive_failures, usize::from(tool == "exec" && failed));
                let governor = RecoveryGovernor::restore_from_session(&mem, &messages, VerificationLevel::Behavioral);
                assert_eq!(governor.stage, failed.then_some(RecoveryStage::Diagnose), "{result} followed by {refusal}");
                assert!(!crate::execution_evidence::exec_succeeded(refusal));
            }
        }
    }
}

#[cfg(test)]
#[path = "recovery_resume_tests.rs"]
mod resume_tests;

#[cfg(test)]
#[path = "recovery_cli_continuity_tests.rs"]
mod cli_continuity_tests;
