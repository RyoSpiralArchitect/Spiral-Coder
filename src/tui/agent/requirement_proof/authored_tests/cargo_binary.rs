//! Preserve the Cargo binary name from a complete, correlated integration test read.
use super::AuthoredTests;
use crate::execution_evidence::{exec_may_have_run, file_edit_succeeded};
use crate::file_tools::read_range::fresh_full_body;
use crate::tui::agent::{
    exec_verification::ExecVerificationContext, recovery_focus::correlated_results, ExecKind,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use syn::{
    visit::{self, Visit},
    Expr, ExprCall, LitStr,
};

#[derive(Debug, Serialize)]
pub(in crate::tui::agent) struct Observation {
    test_path: String,
    read_call_id: String,
    source_line: usize,
    env_key: String,
}

// Retain no arbitrary source text or command. A macro under an unrelated
// expression, in a comment or in a string does not identify a CLI launcher.
fn key(call: &ExprCall) -> Option<(String, usize)> {
    let Expr::Path(func) = call.func.as_ref() else {
        return None;
    };
    let mut segments = func.path.segments.iter().rev();
    if segments.next()?.ident != "new"
        || segments.next()?.ident != "Command"
        || call.args.len() != 1
    {
        return None;
    }
    let Expr::Macro(arg) = call.args.first()? else {
        return None;
    };
    let name = arg.mac.path.get_ident().filter(|id| *id == "env")?;
    let key = arg.mac.parse_body::<LitStr>().ok()?.value();
    let target = key.strip_prefix("CARGO_BIN_EXE_")?;
    (matches!(target.len(), 1..=128)
        && target
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
    .then_some((key, name.span().start().line))
}

#[derive(Default)]
struct Launches(BTreeMap<String, usize>);

impl<'ast> Visit<'ast> for Launches {
    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Some((key, line)) = key(call) {
            self.0.entry(key).or_insert(line);
        }
        visit::visit_expr_call(self, call);
    }
}

fn integration_test(path: &str) -> bool {
    path.strip_prefix("tests/")
        .is_some_and(|p| p.ends_with(".rs") && !p.contains('/'))
}

pub(super) fn project(
    tests: &AuthoredTests,
    messages: &[Value],
    context: &ExecVerificationContext<'_>,
    root: Option<&str>,
) -> Option<Observation> {
    if !tests
        .targets
        .iter()
        .any(|t| t.latest_changed_call_id.is_none() && integration_test(&t.path))
    {
        return None;
    }
    let mut reads = BTreeMap::new();
    for (call, result) in correlated_results(messages) {
        if !matches!(
            call.name.as_str(),
            "read_file" | "write_file" | "apply_diff" | "patch_file" | "exec"
        ) {
            continue;
        }
        let Some(output) = result["content"].as_str() else {
            continue;
        };
        // A refused batch can contain a read of this very file. It observed nothing.
        if !exec_may_have_run(output) || output.trim_start().starts_with("Awaiting approval") {
            continue;
        }
        let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
            continue;
        };
        if call.name == "exec"
            && args["command"]
                .as_str()
                .is_some_and(|cmd| context.classify(cmd).kind == ExecKind::Action)
        {
            reads.clear();
        }
        let Some(raw) = args["path"].as_str() else {
            continue;
        };
        let Some(path) = crate::task_scope::relative_path(raw, root) else {
            continue;
        };
        if !integration_test(&path) || tests.contains(&path) {
            continue;
        }
        if file_edit_succeeded(&call.name, output) || call.name == "read_file" {
            reads.remove(&path);
        }
        if call.name == "read_file" {
            if let Some(source) = fresh_full_body(raw, output)
                .filter(|s| s.len() <= 16_384 && s.contains("CARGO_BIN_EXE_"))
            {
                reads.insert(path, (call.id, source));
            }
        }
    }
    let mut observed: Option<Observation> = None;
    for (test_path, (read_call_id, source)) in reads {
        let mut launches = Launches::default();
        launches.visit_file(&syn::parse_file(source).ok()?);
        for (env_key, source_line) in launches.0 {
            if observed
                .as_ref()
                .is_some_and(|first| first.env_key != env_key)
            {
                return None;
            }
            observed.get_or_insert_with(|| Observation {
                test_path: test_path.clone(),
                read_call_id: read_call_id.clone(),
                source_line,
                env_key,
            });
        }
    }
    observed
}

#[cfg(test)]
mod tests {
    use crate::tui::agent::task_obligations;
    use serde_json::{json, Value};

    const EXISTING: &str = "tests/existing.rs";
    const TARGET: &str = "tests/added.rs";
    const SOURCE: &str =
        "fn launch() {\n std::process::Command::new(env!(\"CARGO_BIN_EXE_example-cli\"));\n}\n";

    fn task() -> Vec<Value> {
        vec![
            json!({"role":"user","content":format!("Test the CLI.\n<task_requirements>\n{}\n</task_requirements>",
            json!({"version":1,"requirements":[{"id":"cli","description":"Add CLI coverage",
              "artifacts":[{"path":TARGET,"kind":"test"}],"checks":[{"command":"cargo test --test added"}]}]}))}),
        ]
    }

    fn result(messages: &mut Vec<Value>, id: &str, name: &str, args: Value, output: &str) {
        messages.extend([
            json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":name,"arguments":args.to_string()}}]}),
            json!({"role":"tool","tool_call_id":id,"content":output}),
        ]);
    }

    fn read(m: &mut Vec<Value>, path: &str, source: &str) {
        let output = format!(
            "[{path}] ({} lines, {} bytes)\n{source}",
            source.lines().count(),
            source.len()
        );
        result(m, path, "read_file", json!({"path":path}), &output);
    }

    fn view(m: &[Value]) -> Value {
        json!(task_obligations::project_advisory(
            m,
            None,
            Some("/project")
        ))["task_requirements"]["authored_tests"]["observed_cli"]
            .clone()
    }

    #[test]
    fn a_refused_read_is_not_a_new_observation_of_the_cli() {
        let mut m = task();
        read(&mut m, EXISTING, SOURCE);
        let initial = view(&m);
        assert!(initial.is_object());
        for error in [
            "GOVERNOR BLOCKED\nMultiple tool calls detected (3).",
            "REJECTED BY USER",
            "Awaiting approval",
        ] {
            result(
                &mut m,
                "retry",
                "read_file",
                json!({"path":EXISTING}),
                error,
            );
            assert_eq!(view(&m), initial);
        }
        read(&mut m, EXISTING, "fn updated() {}\n");
        assert!(view(&m).is_null());
    }

    #[test]
    fn both_roles_keep_an_observed_launcher_only_while_authoring_the_test() {
        let mut m = task();
        let initial = task_obligations::project(&m, None);
        read(&mut m, EXISTING, SOURCE);
        let facts = task_obligations::project_advisory(&m, None, Some("/project"));
        assert_eq!(
            view(&m),
            json!({"test_path":EXISTING,"read_call_id":EXISTING,"source_line":2,"env_key":"CARGO_BIN_EXE_example-cli"})
        );
        assert_eq!(facts.pending_exact_checks, initial.pending_exact_checks);
        assert_eq!(
            facts.task_requirements.pending_artifact_paths,
            initial.task_requirements.pending_artifact_paths
        );
        let coder = task_obligations::prompt_for(&facts, &m).unwrap();
        let row = coder.lines().find(|line| line.starts_with('{')).unwrap();
        let packet: Value =
            serde_json::from_str(row).expect("guidance must stay outside the JSON line");
        assert_eq!(
            packet["task_requirements"]["authored_tests"]["observed_cli"],
            view(&m)
        );
        for prompt in [
            coder,
            crate::observer_action::intervention::prompt(&json!({"task_obligations":facts})),
        ] {
            assert!(
                prompt.contains("CARGO_BIN_EXE_example-cli")
                    && prompt.contains(task_obligations::OBSERVED_CLI_GUIDANCE)
            );
        }
        let mut changed = m.clone();
        result(
            &mut changed,
            "written",
            "write_file",
            json!({"path":TARGET,"content":SOURCE}),
            &format!("OK: wrote '{TARGET}' (3 lines, {} bytes)", SOURCE.len()),
        );
        assert!(view(&changed).is_null());
        let mut rewritten = m.clone();
        result(
            &mut rewritten,
            "rewrite",
            "write_file",
            json!({"path":EXISTING,"content":"new"}),
            &format!("OK: wrote '{EXISTING}' (1 lines, 3 bytes)"),
        );
        assert!(view(&rewritten).is_null());
        let mut shell = m.clone();
        result(
            &mut shell,
            "action",
            "exec",
            json!({"command":"touch changed"}),
            "OK (exit_code: 0)",
        );
        assert!(view(&shell).is_null());
        m.extend(task());
        assert!(view(&m).is_null());
    }

    #[test]
    fn ignores_ambiguous_stale_or_unrelated_binary_names() {
        for (path, body) in [
            ("src/main.rs", SOURCE.to_string()),
            (TARGET, SOURCE.to_string()),
            (EXISTING, format!("/* {SOURCE} */")),
            (EXISTING, SOURCE.replace("Command::new", "some_function")),
            (EXISTING, SOURCE.replace("example-cli", "one two")),
            (EXISTING, SOURCE.replace("env!", "option_env!")),
            (
                EXISTING,
                format!("{SOURCE}{}", SOURCE.replace("example-cli", "other")),
            ),
        ] {
            let mut m = task();
            read(&mut m, path, &body);
            assert!(view(&m).is_null(), "{body}");
        }
        let mut m = task();
        read(&mut m, EXISTING, SOURCE);
        read(
            &mut m,
            "tests/other.rs",
            &SOURCE.replace("example-cli", "other"),
        );
        assert!(view(&m).is_null());
        read(&mut m, "tests/other.rs", SOURCE);
        assert!(view(&m).is_object());
        let mut m = task();
        read(&mut m, EXISTING, SOURCE);
        result(
            &mut m,
            "new",
            "read_file",
            json!({"path":EXISTING}),
            "ERROR reading test",
        );
        assert!(view(&m).is_null());
        m.push(json!({"role":"tool","tool_call_id":"unknown","content":SOURCE}));
        assert!(view(&m).is_null());
    }
}
