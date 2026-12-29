//! Bind the current Observer handoff to the first native Coder response.
use super::{check_catalog::Catalog, task_obligations, ToolCallData};
use crate::agent_session::AgentSession;
use crate::tui::suggestion::{self, ObserverSuggestionEnvelope, ObserverSuggestionKind};
use serde_json::Value;

mod dispatch;
pub(crate) use dispatch::Dispatch;
pub(super) use dispatch::{fresh_id, TranscriptReceipt};

const ACCEPTED_READ: &str = "accepted_observer_read";
pub(super) const EARLY_GATE_REFUSAL: &str = "[Observer selection refused before dispatch]";

/// Only a native, UI-managed decision request expires with the first delivery.
/// The advisory, user text and saved transcript remain available for follow-up.
pub(super) fn is_decision_request(row: &Value) -> bool {
    row["role"] == "system"
        && row["ui_context"] == true
        && row["content"]
            .as_str()
            .is_some_and(|s| s.starts_with("<observer_response_contract "))
}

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
        if let Some(receipt) = stored.borrow_mut().take() {
            if let Some(index) = receipt.row(history) {
                history[index]["observer_dispatch"] = receipt.data;
            }
        }
    });
}

pub(super) fn retain_early_gate_refusal(
    history: &mut Vec<Value>,
    calls: &[ToolCallData],
    reason: &str,
) {
    // The governor has refused the tool turn. Keep the decision receipt and call,
    // without retaining draft reflection/impact blocks that resume would restore.
    let reason = format!("{EARLY_GATE_REFUSAL}\n{reason}");
    super::provider_turn::retain_rejected_calls(history, "", calls, &reason);
    stamp_selection(history);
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

    pub(super) fn matches_call(&self, call: &ToolCallData) -> bool {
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
pub(super) fn read_offer_rows(required: bool) -> Vec<Value> {
    use crate::tui::events;
    use serde_json::json;
    let args = json!({"path":"selected.txt"});
    let session = AgentSession::new(
        Some("/workspace".into()),
        None,
        None,
        None,
        vec![
            json!({"role":"user","content":"Inspect selected.txt and other.txt."}),
            json!({"role":"assistant","tool_calls":[{"id":"prior","function":{"name":"read_file","arguments":args.to_string()}}]}),
            json!({"role":"tool","tool_call_id":"prior","content":"[selected.txt] (2 lines, 4 bytes)\na\nb\n"}),
        ],
    );
    let raw = json!({"summary":"Inspect selected.txt","response_contract":{"required":required, "note":"ONCE_DECISION"},
        "suggestions":[{"kind":"read","suggested_tool":"read_file","suggested_args":args,
        "confidence":0.95,"reason":"RETAIN_ADVICE"}]}).to_string();
    let advice = crate::observer_action::resolve_advice(
        &raw,
        &session.messages,
        None,
        Some("/workspace"),
        Some(8),
    );
    assert!(advice.issue.is_none(), "{:?}", advice.issue);
    let env = advice.envelope.unwrap();
    let action = Observation::from_advice(&env, &session, None, "/workspace").unwrap();
    let contract = events::build_observer_response_contract(&env);
    let (hint, decision) =
        events::observer_prompt_rows(advice.hint, contract.as_ref(), Some(&action));
    assert!(hint
        .as_deref()
        .unwrap()
        .contains("requested_lines_without_complete_receipt_count"));
    hint.into_iter()
        .chain(decision)
        .map(|content| json!({"role":"system","ui_context":true,"content":content}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CHECK: &str = "cargo test --locked --bin spiral-coder -q";
    const ROOT: &str = "/workspace";

    #[test]
    fn optional_and_required_offers_expire_with_the_first_delivery() {
        for required in [false, true] {
            let rows = read_offer_rows(required);
            assert_eq!(rows.iter().filter(|r| is_decision_request(r)).count(), 1);
            for row in rows {
                let text = row["content"].as_str().unwrap();
                if is_decision_request(&row) {
                    assert!(text.contains("decision: accept"));
                    assert!(text.contains("exactly these arguments"));
                    assert_eq!(text.contains("ONCE_DECISION"), required);
                } else {
                    assert!(text.contains("RETAIN_ADVICE"));
                    assert!(!text.contains("decision: accept"));
                    assert!(!text.contains("Accept to select"));
                }
            }
        }
    }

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
        assert!(observation.matches_call(&exec(arguments)));
        assert!(!observation.matches_call(&exec(
            json!({"check_id":"required-1","command":CHECK,"cwd":"/other"})
        )));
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
        assert!(observation.matches_call(&call));
        let mut result = json!({"role":"tool", "recovery_focus":{"version":2}});
        observation.record_read_result(&call, &mut result);
        assert!(accepted_read_result(&result));

        call.arguments = json!({"path":"src/a.rs","start_line":9,"end_line":15}).to_string();
        assert!(!observation.matches_call(&call));
        let mut result = json!({"role":"tool", "recovery_focus":{"version":2}});
        observation.record_read_result(&call, &mut result);
        assert!(!accepted_read_result(&result));
    }
}
