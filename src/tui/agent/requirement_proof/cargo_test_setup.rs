//! A declared Cargo selector can depend on a test the Coder has yet to write.
//! Only native prompt assembly has a trusted workspace. This ephemeral stat
//! never supplies a read, a successful edit, a check or an approval.
use super::{ArtifactKind, Contract};
use crate::tui::agent::task_obligations::TaskObligations;
use serde::Serialize;
use std::{fs, io::ErrorKind, path::Path};

#[derive(Debug, Serialize)]
pub(in crate::tui::agent) struct CargoTestSetup {
    test_path: String,
    cargo_target: String,
    missing_on_disk: bool,
    example_output_requested: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_probe: Option<OutputProbe>,
}

#[derive(Debug, Serialize)]
struct OutputProbe {
    command: String,
    current_success: bool,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn target(path: &str) -> Option<&str> {
    path.strip_prefix("tests/")?
        .strip_suffix(".rs")
        .filter(|name| valid_name(name))
}

// Consider only explicit targets in simple Cargo checks. A filter following
// the libtest separator, a shell fragment or an unrelated target is insufficient.
fn selects(command: &str, name: &str) -> bool {
    let mut args = command.split_ascii_whitespace();
    if command.contains(['\n', '\r']) || args.next() != Some("cargo") || args.next() != Some("test")
    {
        return false;
    }
    let mut selected = false;
    while let Some(arg) = args.next() {
        match arg {
            "--locked" | "--offline" | "--frozen" | "-q" | "--quiet" => {}
            "--test" => match args.next() {
                Some(s) if valid_name(s) => selected |= s == name,
                _ => return false,
            },
            _ => return false,
        }
    }
    selected
}

impl CargoTestSetup {
    pub(in crate::tui::agent) fn project(
        workspace: &str,
        task: &str,
        work: &TaskObligations,
    ) -> Option<Self> {
        let status = &work.task_requirements;
        if status.authored_tests.is_none()
            || !status.pending_baselines.is_empty()
            || !work.can_offer_test_recipe(None)
            || !work.pending_recovery.is_empty()
        {
            return None;
        }
        let Contract { requirements, .. } = super::parse(task).ok()??;
        let pending = &status.pending_artifact_paths;
        let mut paths = std::collections::BTreeSet::new();
        let mut pending_guide = false;
        for requirement in &requirements {
            for artifact in &requirement.artifacts {
                if artifact.is_markdown_document() && pending.contains(&artifact.path) {
                    pending_guide = true;
                }
                if !matches!(artifact.kind, ArtifactKind::Test) {
                    continue;
                }
                let Some(name) = target(&artifact.path) else {
                    continue;
                };
                if requirement
                    .checks
                    .iter()
                    .any(|check| !check.baseline_failure && selects(&check.command, name))
                {
                    paths.insert((&artifact.path, name));
                }
            }
        }
        if paths.len() != 1 {
            return None;
        }
        let (path, name) = paths.pop_first()?;
        if work
            .explicit_edit_paths
            .as_ref()
            .is_some_and(|scope| !scope.allows(path, Some(workspace)))
        {
            return None;
        }
        let prose = task
            .split("<task_requirements>")
            .next()?
            .to_ascii_lowercase();
        let examples = pending_guide
            && (prose.contains("excerpt") || prose.contains("example"))
            && ["observed output", "measured output", "actual output"]
                .iter()
                .any(|s| prose.contains(s));
        let root = Path::new(workspace).canonicalize().ok()?;
        // The conventional top-level parent must itself be a directory.
        // Never follow a link at either level, even a dangling one.
        if !fs::symlink_metadata(root.join("tests")).ok()?.is_dir() {
            return None;
        }
        let missing = match fs::symlink_metadata(root.join(path)) {
            Err(error) if error.kind() == ErrorKind::NotFound && pending.contains(path) => true,
            Ok(meta) if meta.is_file() && !pending.contains(path) && examples => false,
            _ => return None,
        };
        // Keep this separate from required checks. A successful command can
        // still print nothing, or exercise the wrong example.
        let output_probe = (examples && !missing && name.len() <= 128).then(|| {
            let command = format!("cargo test --locked --offline --test {name} -q -- --nocapture");
            OutputProbe {
                current_success: work.current_commands.contains(&command),
                command,
            }
        });
        Some(Self {
            test_path: path.clone(),
            cargo_target: name.to_owned(),
            missing_on_disk: missing,
            example_output_requested: examples,
            output_probe,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::agent::{next_action, task_obligations, ActivePlan};
    use serde_json::{json, Value};

    const TEST: &str = "tests/added.rs";
    const CHECK: &str = "cargo test --locked --offline --test existing --test added -q";

    fn task(prose: &str, check: &str) -> Vec<Value> {
        let requirements = json!({"version":1,"requirements":[{
            "id":"route","description":"Test both cases",
            "artifacts":[{"path":TEST,"kind":"test"},{"path":"guide.md","kind":"documentation"}],
            "checks":[{"command":check}]}]});
        vec![
            json!({"role":"user","content":format!("{prose}\n<task_requirements>\n{requirements}\n</task_requirements>")}),
        ]
    }

    #[test]
    fn both_roles_see_the_missing_input_before_the_check_without_receiving_proof() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("tests")).unwrap();
        let root = tmp.path().to_str();
        let mut m = task(
            "Add CLI tests. Include examples from observed output.",
            CHECK,
        );
        let work = task_obligations::project_at(&m, None, root);
        let plain = task_obligations::project_advisory(&m, None, root);
        assert!(plain.task_requirements.cargo_test_setup.is_none());
        let status = &work.task_requirements;
        assert_eq!(
            json!(status.cargo_test_setup),
            json!({"test_path":TEST,"cargo_target":"added",
            "missing_on_disk":true,"example_output_requested":true})
        );
        assert_eq!(status.pending_artifact_paths, [TEST, "guide.md"]);
        assert_eq!(status.pending, plain.task_requirements.pending);
        assert_eq!(work.pending_exact_checks, [CHECK]);
        assert_eq!(json!(work.minimum_delivery), json!(plain.minimum_delivery));
        assert!(json!(status)["authored_tests"]["absent_test"].is_null());
        let prompt = |remaining| {
            next_action::Contract::project(Some(remaining), &work.pending_exact_checks, status)
                .turn_prompt(&ActivePlan::Missing, status)
        };
        let observer = |turn| {
            crate::observer_action::intervention::prompt(&json!({
            "task_obligations":work,"work_budget":{"next_coder_turn":turn}}))
        };
        for text in [prompt(7), observer("work")] {
            assert!(
                text.contains("Create the scoped test") && text.contains("--nocapture"),
                "{text}"
            );
        }
        for text in [prompt(1), observer("report_only"), observer("exhausted")] {
            assert!(!text.contains("Create the scoped test"), "{text}");
        }
        let body = "#[test] fn check() {}\n";
        fs::write(tmp.path().join(TEST), body).unwrap();
        let present = task_obligations::project_at(&m, None, root);
        assert!(present.task_requirements.cargo_test_setup.is_none());
        m.extend([
            json!({"role":"assistant","tool_calls":[{"id":"write1","function":{"name":"write_file",
                "arguments":json!({"path":TEST,"content":body}).to_string()}}]}),
            json!({"role":"tool","tool_call_id":"write1","content":"OK: wrote 'tests/added.rs' (22 bytes)"}),
        ]);
        let edited = task_obligations::project_at(&m, None, root);
        assert_eq!(
            edited.task_requirements.pending_artifact_paths,
            ["guide.md"]
        );
        let setup = json!(edited.task_requirements.cargo_test_setup);
        assert_eq!(setup["missing_on_disk"], false);
        let probe = "cargo test --locked --offline --test added -q -- --nocapture";
        assert_eq!(
            setup["output_probe"],
            json!({"command":probe,"current_success":false})
        );
        assert!(task_obligations::cargo_setup_guidance(&setup).contains("output_probe.command"));
        assert!(task_obligations::cargo_setup_guidance(&setup).contains("--nocapture"));
        assert!(!task_obligations::cargo_setup_guidance(&setup).contains("Create the scoped test"));
        assert_eq!(edited.pending_exact_checks, [CHECK]);
        m.extend([
            json!({"role":"assistant","tool_calls":[{"id":"probe","function":{"name":"exec","arguments":json!({"command":probe}).to_string()}}]}),
            json!({"role":"tool","tool_call_id":"probe","content":format!("OK (exit_code: 0)\ncwd: {}\nstdout:\nrunning 1 test\ntest result: ok. 1 passed; 0 failed",root.unwrap())}),
        ]);
        let measured = task_obligations::project_at(&m, None, root);
        let setup = json!(measured.task_requirements.cargo_test_setup);
        assert_eq!(setup["output_probe"]["current_success"], true);
        assert!(!task_obligations::cargo_setup_guidance(&setup).contains("output_probe.command"));
        assert_eq!(measured.pending_exact_checks, [CHECK]);
        assert_eq!(
            measured.task_requirements.pending_artifact_paths,
            ["guide.md"]
        );
        m.extend([
            json!({"role":"assistant","tool_calls":[{"id":"write2","function":{"name":"write_file",
                "arguments":json!({"path":TEST,"content":format!("{body}\n")}).to_string()}}]}),
            json!({"role":"tool","tool_call_id":"write2","content":"OK: wrote 'tests/added.rs' (23 bytes)"}),
        ]);
        let stale = task_obligations::project_at(&m, None, root);
        assert_eq!(
            json!(stale.task_requirements.cargo_test_setup)["output_probe"]["current_success"],
            false
        );
    }

    #[test]
    fn no_setup_for_unrelated_unsafe_or_blocked_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_str().unwrap();
        let m = task("Add tests.", CHECK);
        let view = |m: &[Value]| {
            task_obligations::project_at(m, None, Some(root))
                .task_requirements
                .cargo_test_setup
        };
        assert!(view(&m).is_none());
        fs::create_dir(tmp.path().join("tests")).unwrap();
        for other in [
            "cargo test --test other",
            "cargo test -- --test added",
            "cargo test --test added && ls",
            "cargo test --test added-extra",
            "cargo test --test added\n",
            "cargo test --test added --test",
        ] {
            assert!(!selects(other, "added"), "{other}");
        }
        for path in [
            "../tests/added.rs",
            "tests/../../other.rs",
            "tests/add me.rs",
            "tests/--help.rs",
            "tests/sub/main.rs",
        ] {
            assert!(target(path).is_none());
        }
        assert!(view(&task("Allowed paths only:\n- guide.md\n", CHECK)).is_none());
        assert!(view(&task("Add tests.", "cargo test --test existing")).is_none());
        let mut work = task_obligations::project_at(&m, None, Some(root));
        assert!(
            !work
                .task_requirements
                .cargo_test_setup
                .take()
                .unwrap()
                .example_output_requested
        );
        let task = crate::task_origin::root_user_text(&m);
        work.approval_barrier = true;
        assert!(CargoTestSetup::project(root, task, &work).is_none());
        work.approval_barrier = false;
        work.pending_recovery.push("diagnose".into());
        assert!(CargoTestSetup::project(root, task, &work).is_none());
        work.pending_recovery.clear();
        work.task_requirements.pending_baselines.push(CHECK.into());
        assert!(CargoTestSetup::project(root, task, &work).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn neither_linked_test_directory_nor_dangling_test_is_absent() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let m = task("Add tests.", CHECK);
        let setup = || {
            task_obligations::project_at(&m, None, tmp.path().to_str())
                .task_requirements
                .cargo_test_setup
        };
        let dir = tmp.path().join("tests");
        symlink(other.path(), &dir).unwrap();
        assert!(setup().is_none());
        fs::remove_file(&dir).unwrap();
        fs::create_dir(dir).unwrap();
        symlink(other.path().join("missing"), tmp.path().join(TEST)).unwrap();
        assert!(setup().is_none());
    }
}
