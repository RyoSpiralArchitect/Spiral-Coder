//! A focused review may survive a diagnostic detour once the Coder has accepted it.
use super::AuthoredTests;
use crate::tui::suggestion::{
    explicit_response_decision, primary_suggestion, ObserverResponseMode,
    ObserverSuggestionEnvelope, ObserverSuggestionKind,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const KEY: &str = "test_review_offer";
const LIMIT: usize = 1200;

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct AcceptedReview {
    path: String,
    reviewed_edit_call_id: String,
    reason: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    resumed_after: Option<Recheck>,
}

#[derive(Debug, Serialize)]
struct Recheck {
    command: String,
    failed_call_id: String,
    passed_call_id: String,
}

impl AcceptedReview {
    pub(in crate::tui::agent) fn attribution(&self) -> (&str, &str, &str) {
        (&self.path, &self.reviewed_edit_call_id, &self.reason)
    }

    pub(in crate::tui::agent) fn trace(&self) -> Value {
        serde_json::json!({"path":self.path,"reviewed_edit_call_id":self.reviewed_edit_call_id,"resumed_after":self.resumed_after})
    }
}

fn recovered_check(task: &[Value], after_acceptance: &[Value], workspace: &str) -> Option<Recheck> {
    use crate::execution_evidence::{exec_cwd, exec_outcome};
    use crate::tui::agent::{parse_exec_command_from_args, recovery_focus::correlated_results};
    let required = crate::tui::agent::task_harness::benchmark_proof::required_commands(
        crate::task_origin::root_user_text(task),
    );
    let mut failures = std::collections::BTreeMap::new();
    let mut newest = None;
    for (call, result) in correlated_results(after_acceptance) {
        if call.name != "exec" {
            continue;
        }
        let Some(output) = result["content"].as_str() else {
            continue;
        };
        let Some(command) = parse_exec_command_from_args(&call.arguments) else {
            continue;
        };
        if exec_cwd(output) != Some(workspace) || !required.contains(&command) {
            continue;
        }
        match exec_outcome(output) {
            Some(false) => {
                failures.insert(command, call.id);
                newest = None;
            }
            Some(true) => {
                newest = failures.remove(&command).map(|id| Recheck {
                    command,
                    failed_call_id: id,
                    passed_call_id: call.id,
                });
            }
            None => {}
        }
    }
    newest
}

impl AuthoredTests {
    pub(crate) fn attach_review_offer(
        &self,
        continuation: &mut Value,
        reply: &ObserverSuggestionEnvelope,
    ) {
        let Some(primary) = primary_suggestion(reply) else {
            return;
        };
        let [target] = self.targets.as_slice() else {
            return;
        };
        let Some(edit) = target.latest_changed_call_id.as_ref() else {
            return;
        };
        if continuation["role"] != "user"
            || continuation["origin"] != "runtime"
            || !reply.response_contract.required
            || primary.confidence < 0.75
            || primary.kind != ObserverSuggestionKind::Clarify
            || primary.suggested_tool.is_some()
            || !target
                .requirement_ids
                .iter()
                .any(|id| primary.based_on.contains(id))
            || primary.reason.trim().is_empty()
        {
            return;
        }
        continuation["recovery_focus"][KEY] = serde_json::json!(AcceptedReview {
            path: target.path.clone(),
            reviewed_edit_call_id: edit.clone(),
            reason: primary.reason.trim().chars().take(LIMIT).collect(),
            resumed_after: None,
        });
    }

    pub(in crate::tui::agent) fn include_accepted_review(
        &mut self,
        messages: &[Value],
        workspace: Option<&str>,
    ) {
        let task = crate::task_origin::current_task_messages(messages);
        let Some((_, response, decision, mut offer)) = Self::review_response(task) else {
            return;
        };
        if decision == ObserverResponseMode::Accept
            && self.targets.iter().any(|t| {
                t.path == offer.path
                    && t.latest_changed_call_id.as_deref()
                        == Some(offer.reviewed_edit_call_id.as_str())
            })
        {
            offer.resumed_after =
                workspace.and_then(|root| recovered_check(task, &task[response..], root));
            self.accepted_review = Some(offer);
        }
    }

    /// Local runtime offer and the first explicit Coder decision in that continuation.
    pub(in crate::tui::agent) fn review_response(
        task: &[Value],
    ) -> Option<(usize, usize, ObserverResponseMode, AcceptedReview)> {
        let index = task.iter().rposition(|row| {
            row["role"] == "user"
                && row["origin"] == "runtime"
                && row["recovery_focus"][KEY].is_object()
        })?;
        let offer =
            serde_json::from_value::<AcceptedReview>(task[index]["recovery_focus"][KEY].clone())
                .ok()?;
        if offer.reason.trim().is_empty() || offer.reason.chars().count() > LIMIT {
            return None;
        }
        let (i, decision) = task[index + 1..]
            .iter()
            .enumerate()
            .take_while(|(_, r)| r["role"] != "user")
            .filter(|(_, r)| r["role"] == "assistant")
            .find_map(|(i, r)| Some((i, explicit_response_decision(r["content"].as_str()?)?)))?;
        Some((index, index + 1 + i, decision, offer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::agent::task_obligations;
    use serde_json::json;

    const PATH: &str = "tests/catalog.rs";
    const CHECK: &str = "cargo test --locked --test catalog";
    fn receipt(h: &mut Vec<Value>, id: &str, name: &str, args: Value, result: &str) {
        h.push(json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":name,"arguments":args.to_string()}}]}));
        h.push(json!({"role":"tool","tool_call_id":id,"content":result}));
    }
    fn setup() -> (Vec<Value>, ObserverSuggestionEnvelope) {
        let task = format!(
            "Implement the catalog.\n<task_requirements>\n{}\n</task_requirements>",
            json!({"version":1,"requirements":[{"id":"cases","description":"Cover missing input, wrong counts and repeated names.","artifacts":[{"kind":"test","path":PATH}],"checks":[{"command":CHECK}]}]})
        );
        let mut h = vec![json!({"role":"user","content":task})];
        receipt(
            &mut h,
            "original",
            "write_file",
            json!({"path":PATH,"content":"fn a() {}"}),
            "OK: wrote 'tests/catalog.rs' (1 lines, 9 bytes)",
        );
        let advice=serde_json::from_value(json!({"response_contract":{"required":true},"suggestions":[{"kind":"clarify","confidence":0.92,"reason":"Compare both counts.","suggested_tool":null,"suggested_args":{},"based_on":["cases","task_obligations"]}]})).unwrap();
        (h, advice)
    }
    fn offer(h: &[Value], a: &ObserverSuggestionEnvelope) -> Value {
        let mut m = crate::task_origin::user_message(
            "Continue.",
            crate::task_origin::MessageOrigin::Runtime,
        );
        task_obligations::record_test_review_offer(h, None, &mut m, a);
        m
    }
    fn view(h: &[Value]) -> Value {
        let facts = task_obligations::project_advisory(h, None, Some("/work"));
        json!(facts)["task_requirements"]["authored_tests"]["accepted_review"].clone()
    }
    #[test]
    fn accepted_test_comparison_returns_with_its_recheck_and_expires_on_test_edit() {
        let (mut h, a) = setup();
        let marker = offer(&h, &a);
        assert!(
            !crate::task_origin::provider_messages(std::slice::from_ref(&marker))[0]
                .to_string()
                .contains(KEY)
        );
        h.push(marker);
        assert!(view(&h).is_null());
        h.push(json!({"role":"assistant","content":"[Observer response]\ndecision: accept\nreason: Compare the counts."}));
        assert_eq!(view(&h)["reviewed_edit_call_id"], "original");
        receipt(
            &mut h,
            "failed",
            "exec",
            json!({"command":CHECK}),
            "FAILED (exit_code: 1)\ncwd: /work",
        );
        receipt(
            &mut h,
            "fix",
            "patch_file",
            json!({"path":"src/lib.rs"}),
            "OK: patched 'src/lib.rs'",
        );
        assert!(view(&h)["resumed_after"].is_null());
        h.push(crate::task_origin::user_message(
            "Continue.",
            crate::task_origin::MessageOrigin::Runtime,
        ));
        receipt(
            &mut h,
            "wrong-root",
            "exec",
            json!({"command":CHECK}),
            "OK (exit_code: 0)\ncwd: /elsewhere",
        );
        assert!(view(&h)["resumed_after"].is_null());
        receipt(
            &mut h,
            "passed",
            "exec",
            json!({"command":CHECK}),
            "OK (exit_code: 0)\ncwd: /work",
        );
        assert_eq!(
            view(&h)["resumed_after"],
            json!({"command":CHECK,"failed_call_id":"failed","passed_call_id":"passed"})
        );
        receipt(
            &mut h,
            "denied",
            "patch_file",
            json!({"path":PATH}),
            "REJECTED BY USER",
        );
        assert_eq!(view(&h)["path"], PATH);
        receipt(
            &mut h,
            "new-tests",
            "patch_file",
            json!({"path":PATH}),
            "OK: patched 'tests/catalog.rs'",
        );
        assert!(view(&h).is_null());
    }
    #[test]
    fn other_roles_turns_and_unlinked_suggestions_do_not_grant_acceptance() {
        let (h, mut advice) = setup();
        for decision in ["override", "defer"] {
            let mut history = h.clone();
            history.push(offer(&h, &advice));
            history.push(json!({"role":"assistant","content":format!("[Observer response]\ndecision: {decision}")}));
            history.push(
                json!({"role":"assistant","content":"[Observer response]\ndecision: accept"}),
            );
            assert!(view(&history).is_null());
        }
        for later in [
            crate::task_origin::MessageOrigin::Runtime,
            crate::task_origin::MessageOrigin::User,
        ] {
            let mut history = h.clone();
            history.push(offer(&h, &advice));
            history.push(crate::task_origin::user_message("Later", later));
            history.push(
                json!({"role":"assistant","content":"[Observer response]\ndecision: accept"}),
            );
            assert!(view(&history).is_null());
        }
        advice.suggestions[0].based_on = vec!["other".into()];
        assert!(offer(&h, &advice)["recovery_focus"].is_null());
    }
}
