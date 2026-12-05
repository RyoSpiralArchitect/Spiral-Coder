/// Run the project's test command after a file edit. Returns a formatted result string.
/// Capped at 120 seconds; preserve bounded diagnostics before shortening output.
#[cfg(test)]
pub(super) async fn run(cmd: &str, cwd: &str) -> String {
    observed(cmd, cwd, &[], &mut None).await
}

pub(super) async fn observed(
    cmd: &str,
    cwd: &str,
    messages: &[serde_json::Value],
    receipt: &mut Option<crate::cargo_inputs::Receipt>,
) -> String {
    // Keep an unrelated project default out of the task's verification path.
    let task = crate::task_origin::root_user_text(messages);
    let required = super::requirement_proof::required_commands(task);
    if !required.is_empty()
        && !required.iter().any(|command| command.as_str() == cmd)
        && crate::project::is_inferred_test_command(cwd, cmd)
    {
        return String::new();
    }

    let probe = crate::cargo_inputs::Probe::start(messages, cmd, cwd, cwd);
    let mut command = tokio::process::Command::new(if cfg!(target_os = "windows") {
        "powershell"
    } else {
        "sh"
    });
    crate::runtime_storage::configure_child(&mut command);
    let fut = command
        .args(if cfg!(target_os = "windows") {
            vec!["-Command", cmd]
        } else {
            vec!["-c", cmd]
        })
        .current_dir(cwd)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output();

    match tokio::time::timeout(std::time::Duration::from_secs(120), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let exit = out.status.code().unwrap_or(-1);
            *receipt = probe.map(|p| p.finish(exit == 0, &stdout, &stderr));
            super::failure_diagnostics::automatic_test_output(&stdout, &stderr, exit, cwd)
        }
        failure => {
            *receipt = probe.map(|p| p.finish(false, "", ""));
            let diagnostic = match failure {
                Ok(Err(e)) => format!("error running test: {e}"),
                _ => "test timed out after 120s".to_string(),
            };
            super::failure_diagnostics::automatic_test_output("", &diagnostic, -1, cwd)
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn declared_checks_bound_the_implicit_project_test() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str().unwrap();
        let focused = "printf passed > focused-check";
        let inferred = "cargo test 2>&1";
        let configured = "printf passed > project-check";
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        let task = format!(
            "Update a source file.\n<task_requirements>\n{}\n</task_requirements>",
            serde_json::json!({
                "version": 1,
                "requirements": [{
                    "id": "source",
                    "description": "Check the edited source",
                    "artifacts": [{"path":"file.rs", "kind":"source"}],
                    "checks": [{"command":focused}],
                }],
            })
        );
        let messages = [serde_json::json!({"role":"user", "content":task})];
        let result = observed(inferred, root, &messages, &mut None).await;
        assert!(result.is_empty(), "{result}");
        std::fs::write(
            dir.path().join(".spiral-coder.md"),
            format!("test_cmd: {inferred}\n"),
        )
        .unwrap();
        assert!(!crate::project::is_inferred_test_command(root, inferred));

        let result = observed(focused, root, &messages, &mut None).await;
        assert!(result.contains("[auto-test] ✓ PASSED (exit 0)"), "{result}");
        assert!(dir.path().join("focused-check").is_file());

        let result = observed(configured, root, &messages, &mut None).await;
        assert!(result.contains("[auto-test] ✓ PASSED (exit 0)"), "{result}");
        assert!(dir.path().join("project-check").is_file());
        std::fs::remove_file(dir.path().join("project-check")).unwrap();
        let messages = [serde_json::json!({"role":"user", "content":"Update a source file."})];
        let result = observed(configured, root, &messages, &mut None).await;
        assert!(result.contains("[auto-test] ✓ PASSED (exit 0)"), "{result}");
        assert!(dir.path().join("project-check").is_file());
    }

    #[tokio::test]
    async fn edit_triggered_tests_use_the_run_cache_and_keep_native_status() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("workspace");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("sample.py"), "value = 42\n").unwrap();
        let storage =
            crate::runtime_storage::RuntimeStorage::create(&root, &dir.path().join("run")).unwrap();
        let output = storage.output().to_owned();
        crate::runtime_storage::scope(Some(storage), async {
            let result = run(
                "python3 -S -c 'import sample; assert sample.value == 42'",
                root.to_str().unwrap(),
            )
            .await;
            assert!(result.contains("[auto-test] ✓ PASSED (exit 0)"), "{result}");
            let failed = run(
                "python3 -S -c 'import sample; assert sample.value == 0'",
                root.to_str().unwrap(),
            )
            .await;
            assert!(failed.contains("[auto-test] ✗ FAILED (exit 1)"), "{failed}");
        })
        .await;
        assert!(!root.join("__pycache__").exists());
        assert!(output.join("cache/python").is_dir());
    }
}
