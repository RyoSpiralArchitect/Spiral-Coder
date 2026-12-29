//! A failed read of a declared test can tell both roles what still needs creating.
//! No workspace access and no execution, approval or verification credit.
use super::AuthoredTests;
use crate::execution_evidence::{exec_may_have_run, file_edit_succeeded};
use crate::tui::agent::{
    exec_verification::ExecVerificationContext,
    recovery_focus::{correlated_results, marked_absent_declared_artifact},
    ExecKind,
};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub(in crate::tui::agent) struct Observation {
    pub(in crate::tui::agent) path: String,
    read_call_id: String,
}

pub(super) fn project(
    tests: &AuthoredTests,
    messages: &[Value],
    context: &ExecVerificationContext<'_>,
    root: Option<&str>,
) -> Option<Observation> {
    if !messages.iter().any(marked_absent_declared_artifact) {
        return None;
    }
    let mut latest: Option<Observation> = None;
    for (call, result) in correlated_results(messages) {
        let Some(output) = result["content"].as_str() else {
            continue;
        };
        if !exec_may_have_run(output) || output.trim_start().starts_with("Awaiting approval") {
            continue;
        }
        let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
            continue;
        };
        if call.name == "exec" {
            if args["command"]
                .as_str()
                .is_none_or(|cmd| context.classify(cmd).kind == ExecKind::Action)
            {
                latest = None;
            }
            continue;
        }
        if call.name != "read_file" && !file_edit_succeeded(&call.name, output) {
            continue;
        }
        let Some(raw) = args["path"].as_str() else {
            continue;
        };
        let Some(path) = crate::task_scope::relative_path(raw, root) else {
            continue;
        };
        if latest
            .as_ref()
            .is_some_and(|observation| observation.path == path)
        {
            latest = None;
        }
        if call.name == "read_file"
            && marked_absent_declared_artifact(result)
            && output.starts_with(&format!("ERROR reading '{raw}':"))
            && tests
                .targets
                .iter()
                .any(|t| t.path == path && t.latest_changed_call_id.is_none())
        {
            latest = Some(Observation {
                path,
                read_call_id: call.id,
            });
        }
    }
    latest
}

#[cfg(test)]
mod tests {
    use crate::tui::agent::{next_action::Contract, task_obligations, ActivePlan};
    use serde_json::{json, Value};

    const TEST: &str = "tests/added.rs";
    const CHECK: &str = "cargo test --test added";

    fn task() -> Vec<Value> {
        vec![
            json!({"role":"user","content":format!("Test the CLI.\n<task_requirements>\n{}\n</task_requirements>",
            json!({"version":1,"requirements":[{"id":"cli","description":"Add CLI coverage",
              "artifacts":[{"path":TEST,"kind":"test"},{"path":"guide.md","kind":"documentation"}],
              "checks":[{"command":CHECK}]}]}))}),
        ]
    }

    fn result(m: &mut Vec<Value>, name: &str, args: Value, output: &str, marked: bool) {
        let id = format!("call-{}", m.len());
        m.extend([
            json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":name,"arguments":args.to_string()}}]}),
            json!({"role":"tool","tool_call_id":id,"content":output,"recovery_focus":{"absent_declared_artifact":marked}}),
        ]);
    }

    fn view(m: &[Value]) -> Value {
        json!(task_obligations::project(m, None))["task_requirements"]["authored_tests"]
            ["absent_test"]
            .clone()
    }

    #[test]
    fn only_a_marked_pending_test_read_can_prioritize_creation_before_a_dependent_check() {
        let mut m = task();
        let initial = task_obligations::project(&m, None);
        for (path, marked) in [
            (TEST, false),
            ("guide.md", true),
            ("tests/outside.rs", true),
        ] {
            result(
                &mut m,
                "read_file",
                json!({"path":path}),
                &format!("ERROR reading '{path}': missing"),
                marked,
            );
            assert!(view(&m).is_null());
        }
        let mut m = task();
        result(
            &mut m,
            "read_file",
            json!({"path":TEST}),
            &format!("ERROR reading '{TEST}': missing"),
            true,
        );
        let expected = json!({"path":TEST,"read_call_id":"call-1"});
        assert_eq!(view(&m), expected);
        result(
            &mut m,
            "read_file",
            json!({"path":TEST}),
            "GOVERNOR BLOCKED",
            false,
        );
        assert_eq!(view(&m), expected);
        let facts = task_obligations::project(&m, None);
        let requirements = &facts.task_requirements;
        assert_eq!(facts.pending_exact_checks, initial.pending_exact_checks);
        assert_eq!(
            requirements.pending_artifact_paths,
            initial.task_requirements.pending_artifact_paths
        );
        let contract = |remaining| {
            Contract::project(Some(remaining), &facts.pending_exact_checks, requirements)
        };
        let prompt = |contract: Contract| contract.turn_prompt(&ActivePlan::Missing, requirements);
        let coder = prompt(contract(2));
        assert!(coder.contains(TEST) && coder.contains("before a check that depends on it"));
        let observer =
            crate::observer_action::intervention::prompt(&json!({"task_obligations":facts}));
        assert!(observer.contains(TEST) && observer.contains("absent_test"));
        let brief: Value = serde_json::from_str(observer.lines().nth(1).unwrap()).unwrap();
        assert_eq!(brief["absent_test"], expected);
        for turn in ["work", "report_only", "exhausted"] {
            let observer = crate::observer_action::intervention::prompt(&json!({
                "task_obligations":facts,"work_budget":{"next_coder_turn":turn}
            }));
            assert_eq!(
                observer.contains("create it before dependent checks"),
                turn == "work"
            );
            assert_eq!(observer.matches("call-1").count(), 1);
        }
        for field in [
            "required_diagnostic_read",
            "required_recheck",
            "report_repair",
        ] {
            let mut packet =
                json!({"task_obligations":facts, "work_budget":{"next_coder_turn":"work"}});
            packet["task_obligations"][field] = json!("active");
            let text = crate::observer_action::intervention::prompt(&packet);
            assert!(
                !text.contains("create it before dependent checks"),
                "{field}"
            );
        }
        assert!(!prompt(contract(1)).contains("author this test"));
        assert!(!prompt(contract(2).with_recheck(Some(CHECK.into()))).contains("author this test"));
        for (tool, args, output) in [
            (
                "read_file",
                json!({"path":TEST}),
                "ERROR reading 'tests/added.rs': denied",
            ),
            (
                "read_file",
                json!({"path":TEST}),
                "[tests/added.rs] (1 lines, 1 bytes)\nx",
            ),
            (
                "write_file",
                json!({"path":TEST,"content":"x"}),
                "OK: wrote 'tests/added.rs' (1 lines, 1 bytes)",
            ),
            (
                "exec",
                json!({"command":"touch changed"}),
                "OK (exit_code: 0)",
            ),
        ] {
            let mut other = m.clone();
            result(&mut other, tool, args, output, false);
            assert!(view(&other).is_null(), "{tool}");
        }
        m.extend(task());
        assert!(view(&m).is_null());
    }

    #[test]
    fn a_missing_test_does_not_prompt_an_out_of_scope_or_unapproved_write() {
        let mut m = task();
        result(
            &mut m,
            "read_file",
            json!({"path":TEST}),
            &format!("ERROR reading '{TEST}': missing"),
            true,
        );
        assert!(view(&m).is_object());
        for path in [TEST, "guide.md"] {
            let mut scoped = m.clone();
            scoped[0]["content"] = json!(format!(
                "Allowed paths only:\n- {path}\n\n{}",
                m[0]["content"].as_str().unwrap()
            ));
            assert_eq!(view(&scoped).is_object(), path == TEST);
        }
        for output in ["Awaiting approval", "REJECTED BY USER"] {
            let mut held = m.clone();
            result(
                &mut held,
                "write_file",
                json!({"path":TEST,"content":"x"}),
                output,
                false,
            );
            assert!(view(&held).is_null());
            let facts = task_obligations::project(&held, None);
            assert!(facts
                .task_requirements
                .pending_artifact_paths
                .iter()
                .any(|p| p == TEST));
            assert_eq!(facts.pending_exact_checks, vec![CHECK]);
        }
    }
}
