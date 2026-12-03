//! Bind the current Observer handoff to the first native Coder response.
use super::{check_catalog::Catalog, task_obligations, ToolCallData};
use crate::agent_session::AgentSession;
use crate::tui::suggestion::{
    self, ObserverResponseMode, ObserverSuggestionEnvelope, ObserverSuggestionKind,
};
use serde_json::Value;

mod dispatch;
pub(crate) use dispatch::Dispatch;
pub(super) use dispatch::{fresh_id, TranscriptReceipt};

const ACCEPTED_READ: &str = "accepted_observer_read";

pub(super) fn accepted_read_result(message: &Value) -> bool {
    message[super::recovery_focus::METADATA_KEY][ACCEPTED_READ] == Value::Bool(true)
}

#[derive(Clone)]
pub(crate) struct Observation {
    tool: &'static str,
    arguments: Value,
    wire_arguments: Value,
    source_range: bool,
}

tokio::task_local! {
    static OBSERVATION: Option<Observation>;
    static DISPATCH: Option<Dispatch>;
    static TRANSCRIPT_RECEIPT: std::cell::RefCell<Option<TranscriptReceipt>>;
}

pub(crate) async fn scope<F: std::future::Future>(
    action: Option<Observation>,
    dispatch: Option<Dispatch>,
    future: F,
) -> F::Output {
    OBSERVATION
        .scope(
            action,
            DISPATCH.scope(
                dispatch,
                TRANSCRIPT_RECEIPT.scope(Default::default(), future),
            ),
        )
        .await
}

pub(super) fn record_selection(receipt: TranscriptReceipt) {
    let _ = TRANSCRIPT_RECEIPT.try_with(|stored| *stored.borrow_mut() = Some(receipt));
}

pub(super) fn stamp_selection(history: &mut [Value]) {
    let _ = TRANSCRIPT_RECEIPT.try_with(|stored| {
        let mut stored = stored.borrow_mut();
        if let Some((receipt, index)) = stored.as_ref().and_then(|r| Some((r, r.row(history)?))) {
            history[index]["observer_dispatch"] = receipt.data.clone();
            *stored = None;
        }
    });
}

pub(super) fn autosave_history(history: &[Value]) -> std::borrow::Cow<'_, [Value]> {
    let mut saved = std::borrow::Cow::Borrowed(history);
    let _ = TRANSCRIPT_RECEIPT.try_with(|stored| {
        if let Some(receipt) = stored.borrow().as_ref() {
            if let Some(index) = receipt.row(history) {
                if history[index].get("observer_dispatch").is_none() {
                    saved.to_mut()[index]["observer_dispatch"] = receipt.data.clone();
                }
            }
        }
    });
    saved
}

pub(super) fn current_dispatch() -> Option<Dispatch> {
    DISPATCH.try_with(Clone::clone).ok().flatten()
}

pub(super) fn current() -> Option<Observation> {
    OBSERVATION.try_with(Clone::clone).ok().flatten()
}

impl Observation {
    pub(crate) fn from_advice(
        envelope: &ObserverSuggestionEnvelope,
        session: &AgentSession,
        test_command: Option<&str>,
        tool_root: &str,
    ) -> Option<Self> {
        let action = suggestion::primary_suggestion(envelope)?;
        if action.confidence < 0.75 || session.tool_root.as_deref() != Some(tool_root) {
            return None;
        }
        match (action.kind, action.suggested_tool.as_deref()) {
            (ObserverSuggestionKind::Read, Some("read_file")) => Some(Self {
                tool: "read_file",
                arguments: action.suggested_args.clone(),
                wire_arguments: action.suggested_args.clone(),
                source_range: Self::is_source_range(
                    &action.suggested_args,
                    session,
                    test_command,
                    tool_root,
                ),
            }),
            (ObserverSuggestionKind::Verify, Some("exec")) => {
                Self::verification(&action.suggested_args, session, test_command, tool_root)
            }
            _ => None,
        }
    }

    fn is_source_range(
        args: &Value,
        session: &AgentSession,
        test_command: Option<&str>,
        root: &str,
    ) -> bool {
        let Ok(read) =
            serde_json::from_value::<crate::file_tools::read_range::ReadRequest>(args.clone())
        else {
            return false;
        };
        if !read.is_range() {
            return false;
        }
        let focus = super::recovery_focus::RecoveryFocus::from_messages(
            &session.messages,
            Some(root),
            test_command,
        );
        focus
            .diagnostic_followup(&session.messages, Some(root))
            .is_some_and(|followup| followup.accepts_source_range(&read, root))
    }

    fn verification(
        args: &Value,
        session: &AgentSession,
        test_command: Option<&str>,
        root: &str,
    ) -> Option<Self> {
        let obligations =
            task_obligations::project_advisory(&session.messages, test_command, Some(root));
        if obligations.required_diagnostic_read.is_some() {
            return None;
        }
        let mut selection = ToolCallData {
            id: String::new(),
            name: "exec".into(),
            arguments: args.to_string(),
            thought_signature: None,
        };
        let task = crate::task_origin::root_user_text(&session.messages);
        Catalog::from_root(task)
            .with_comparison(obligations.diagnostic_followup.as_ref())
            .with_input_probe(obligations.input_probe.as_ref())
            .resolve(&mut selection, Some(root))
            .ok()?;
        let arguments: Value = serde_json::from_str(&selection.arguments).ok()?;
        let command = arguments["command"].as_str()?;
        let cwd = arguments["cwd"]
            .as_str()
            .or(session.cur_cwd.as_deref())
            .unwrap_or(root);
        let is_pending_exact = cwd == root
            && obligations
                .pending_exact_checks
                .iter()
                .any(|c| c == command)
            && obligations
                .required_recheck
                .as_deref()
                .is_none_or(|c| c == command)
            && super::exec_verification::ExecVerificationContext::from_messages(
                test_command,
                &session.messages,
            )
            .classify(command)
            .kind
                == super::ExecKind::Verify;
        let is_focused_comparison = obligations
            .diagnostic_followup
            .is_some_and(|followup| followup.matches_unittest_comparison(&arguments));
        let is_fixture_probe = cwd == root
            && obligations.required_recheck.is_none()
            && obligations
                .input_probe
                .as_ref()
                .is_some_and(|p| p.check.command == command);
        (is_pending_exact || is_focused_comparison || is_fixture_probe).then_some(Self {
            tool: "exec",
            arguments,
            wire_arguments: args.clone(),
            source_range: false,
        })
    }

    pub(crate) fn guidance(&self) -> String {
        let next = if self.source_range {
            " Accepting this source read means making it your next native action. Use override or defer when choosing a different action."
        } else {
            ""
        };
        format!(
            "[Current Observer observation]\nAccept this observation only if it advances the current task. Use the admitted plan. Put the local purpose in think.goal and keep the original goal and acceptance criteria if revising the steps. To use this handoff, give decision: accept in the Observer response and emit one native {} with exactly these arguments: {}. For exec, think.next may be @observer. Required diagnosis, scope, approval and verification still apply.{next}",
            self.tool, self.wire_arguments,
        )
    }

    pub(super) fn matches_accepted_call(&self, call: &ToolCallData, text: &str) -> bool {
        suggestion::explicit_response_decision(text) == Some(ObserverResponseMode::Accept)
            && self.matches_call(call)
    }

    pub(super) fn source_read_selection_issue(
        &self,
        call: &ToolCallData,
        text: &str,
    ) -> Option<String> {
        (self.source_range
            && suggestion::explicit_response_decision(text) == Some(ObserverResponseMode::Accept)
            && !self.matches_call(call))
            .then(|| format!(
                "[Observer source read] The accept decision selected read_file with exactly these arguments: {}. The attempted {} did not run. Keep the admitted plan. To accept, set think.tool to read_file and issue that one call. To choose a different action, use decision: override or decision: defer and explain why. Normal gates still apply.",
                self.wire_arguments, call.name,
            ))
    }

    fn matches_call(&self, call: &ToolCallData) -> bool {
        call.name == self.tool
            && serde_json::from_str::<Value>(&call.arguments)
                .is_ok_and(|arguments| arguments == self.arguments)
    }

    pub(super) fn record_read_result(&self, call: &ToolCallData, message: &mut Value) {
        if call.name == "read_file" && self.matches_call(call) {
            message[super::recovery_focus::METADATA_KEY][ACCEPTED_READ] = Value::Bool(true);
        }
    }

    pub(super) fn command(&self) -> Option<&str> {
        self.arguments["command"].as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CHECK: &str = "cargo test --locked --bin spiral-coder -q";
    const ROOT: &str = "/workspace";
    const ACCEPT: &str = "[Observer response]\ndecision: accept";

    fn session(cwd: &str) -> AgentSession {
        AgentSession::new(
            Some(ROOT.into()),
            None,
            Some(cwd.into()),
            None,
            vec![
                json!({"role":"user","content":format!("Repair the application.\nRun exactly: {CHECK}")}),
            ],
        )
    }

    fn advice(kind: &str, tool: &str, args: Value, confidence: f32) -> ObserverSuggestionEnvelope {
        serde_json::from_value(json!({
            "summary":"One observation","suggestions":[{"kind":kind,"reason":"Observe the current result",
                "confidence":confidence,"suggested_tool":tool,"suggested_args":args}]
        }))
        .unwrap()
    }

    fn exec(args: Value) -> ToolCallData {
        ToolCallData {
            id: "selected".into(),
            name: "exec".into(),
            arguments: args.to_string(),
            thought_signature: None,
        }
    }

    #[test]
    fn selected_check_keeps_wire_shape_and_requires_exact_resolved_call() {
        let env = advice("verify", "exec", json!({"check_id":"required-1"}), 0.95);
        let observation = Observation::from_advice(&env, &session(ROOT), None, ROOT).unwrap();
        assert!(observation
            .guidance()
            .contains(r#"{"check_id":"required-1"}"#));
        let arguments = json!({"check_id":"required-1","command":CHECK,"cwd":ROOT});
        assert!(observation.matches_accepted_call(&exec(arguments.clone()), ACCEPT));
        assert!(!observation.matches_accepted_call(&exec(arguments.clone()), "decision: override"));
        assert!(!observation.matches_accepted_call(&exec(arguments), "Proceed"));
        assert!(!observation.matches_accepted_call(
            &exec(json!({"check_id":"required-1","command":CHECK,"cwd":"/other"})),
            ACCEPT
        ));
    }

    #[test]
    fn unrelated_commands_uncertain_advice_and_new_roots_supply_no_observation() {
        for (kind, tool, args, confidence, cwd, root) in [
            (
                "verify",
                "exec",
                json!({"command":"git status"}),
                0.95,
                ROOT,
                ROOT,
            ),
            (
                "verify",
                "exec",
                json!({"command":CHECK}),
                0.95,
                "/other",
                ROOT,
            ),
            (
                "read",
                "read_file",
                json!({"path":"src/lib.rs"}),
                0.74,
                ROOT,
                ROOT,
            ),
            (
                "read",
                "read_file",
                json!({"path":"src/lib.rs"}),
                0.95,
                ROOT,
                "/other",
            ),
            (
                "edit",
                "patch_file",
                json!({"path":"src/lib.rs","search":"x","replace":"y"}),
                0.95,
                ROOT,
                ROOT,
            ),
        ] {
            let env = advice(kind, tool, args, confidence);
            assert!(Observation::from_advice(&env, &session(cwd), None, root).is_none());
        }
    }
    #[test]
    fn accepted_observer_read_receipt_keeps_exact_arguments() {
        let args = json!({"path":"src/a.rs","start_line":9,"end_line":16});
        let observation = Observation {
            tool: "read_file",
            arguments: args.clone(),
            wire_arguments: args.clone(),
            source_range: false,
        };
        let mut call = ToolCallData {
            id: "read".into(),
            name: "read_file".into(),
            arguments: args.to_string(),
            thought_signature: None,
        };
        assert!(observation.matches_accepted_call(&call, ACCEPT));
        let mut result = json!({"role":"tool", "recovery_focus":{"version":2}});
        observation.record_read_result(&call, &mut result);
        assert!(accepted_read_result(&result));

        call.arguments = json!({"path":"src/a.rs","start_line":9,"end_line":15}).to_string();
        assert!(!observation.matches_accepted_call(&call, ACCEPT));
        let mut result = json!({"role":"tool", "recovery_focus":{"version":2}});
        observation.record_read_result(&call, &mut result);
        assert!(!accepted_read_result(&result));
    }
    #[test]
    fn conflicting_accept_gets_specific_read_feedback_without_forcing_an_override() {
        let read = json!({"path":"src/a.rs","start_line":10,"end_line":20});
        let observation = Observation {
            tool: "read_file",
            arguments: read.clone(),
            wire_arguments: read.clone(),
            source_range: true,
        };
        let mut call = ToolCallData {
            id: "candidate".into(),
            name: "patch_file".into(),
            arguments: "{}".into(),
            thought_signature: None,
        };
        let issue = observation
            .source_read_selection_issue(&call, ACCEPT)
            .unwrap();
        assert!(issue.contains(&read.to_string()));
        for decision in ["decision: override", "decision: defer", "No decision"] {
            assert!(observation
                .source_read_selection_issue(&call, decision)
                .is_none());
        }
        call.name = "read_file".into();
        call.arguments = read.to_string();
        assert!(observation
            .source_read_selection_issue(&call, ACCEPT)
            .is_none());
    }
}
