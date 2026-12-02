//! Shared boundary between a rejected command and a possibly executed action.

/// Correlate the result with its tool call before using this predicate. Unknown
/// failures are conservative: a process may have changed files before failing.
pub(crate) fn exec_may_have_run(content: &str) -> bool {
    let header = content.trim_start().lines().next().unwrap_or("");
    !header.starts_with("GOVERNOR BLOCKED") && !header.starts_with("REJECTED BY USER")
}

/// The runtime inserts this header immediately after the first status or hint
/// line. Web receipts may include duration first, and older successful
/// history digests inserted their marker ahead of the native headers.
pub(crate) fn exec_cwd(content: &str) -> Option<&str> {
    exec_directories(content).map(|(cwd, _)| cwd)
}

pub(crate) fn exec_final_cwd(content: &str) -> Option<&str> {
    exec_directories(content).map(|(cwd, after)| after.unwrap_or(cwd))
}

fn exec_directories(content: &str) -> Option<(&str, Option<&str>)> {
    let mut headers = content.lines().skip(1);
    let mut line = headers.next()?;
    if exec_succeeded(content) && history_digest_marker(line) {
        line = headers.next()?;
    }
    if line
        .strip_prefix("duration_ms: ")
        .is_some_and(decimal_field)
    {
        line = headers.next()?;
    }
    let cwd = line.strip_prefix("cwd: ").filter(|cwd| !cwd.is_empty())?;
    let after = headers
        .next()
        .and_then(|line| line.strip_prefix("cwd_after: "))
        .filter(|cwd| !cwd.is_empty());
    Some((cwd, after))
}

fn history_digest_marker(line: &str) -> bool {
    let Some((counts, chars)) = line
        .strip_prefix("[history digest — kept ")
        .and_then(|s| s.strip_suffix(" chars]"))
        .and_then(|s| s.split_once(" lines, "))
    else {
        return false;
    };
    let Some((kept, total)) = counts.split_once('/') else {
        return false;
    };
    [kept, total, chars].into_iter().all(decimal_field)
}

fn decimal_field(n: &str) -> bool {
    !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
}

/// Trust only the runtime status header, optionally compacted by output pruning.
pub(crate) fn exec_succeeded(content: &str) -> bool {
    let header = content.trim_start().lines().next().unwrap_or("");
    let Some(suffix) = header.strip_prefix("OK (exit_code: 0)") else {
        return false;
    };
    valid_status_suffix(suffix)
}

fn valid_status_suffix(suffix: &str) -> bool {
    suffix.is_empty()
        || suffix
            .strip_prefix(" [pruned ")
            .and_then(|suffix| suffix.strip_suffix("L]"))
            .is_some_and(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
}

/// Confirm a runtime outcome before shortening its display text. Unknown tool
/// errors may have executed, but are not evidence of a failed baseline check.
/// Legacy TUI and Web failures put recovery hints before the status header.
pub(crate) fn exec_outcome(content: &str) -> Option<bool> {
    if exec_succeeded(content) {
        return Some(true);
    }
    for line in content.trim_start().lines() {
        if let Some((code, suffix)) = line
            .strip_prefix("FAILED (exit_code: ")
            .and_then(|rest| rest.split_once(')'))
        {
            return (code.parse::<i32>().is_ok() && (suffix == "." || valid_status_suffix(suffix)))
                .then_some(false);
        }
        // Only the runtime's diagnostic envelope may precede a failure status.
        // Stop at success/refusal/approval, unknown errors or stdout/stderr;
        // never search arbitrary command output for a convenient FAILED line.
        let line = line.trim();
        let diagnostic = line.is_empty()
            || [
                "⚠ ENVIRONMENT ERROR:",
                "⚠ SYNTAX ERROR:",
                "⚠ PATH ERROR:",
                "⚠ DEPENDENCY ERROR:",
                "⚠ NETWORK ERROR:",
                "⚠ LOGIC ERROR:",
                "⚠ LOGIC/TEST ERROR:",
                "HINT: ",
                "cwd: ",
                "cwd_after: ",
                "NOTE: cwd_after was outside tool_root; ignored: ",
                "NOTE: command returned exit_code=0 but was treated as failure.",
                "NOTE: command escaped tool_root and was treated as failure.",
                "reason: ",
                "- ",
            ]
            .iter()
            .any(|prefix| line.starts_with(prefix))
            || matches!(
                line,
                "ERROR_DIGEST:"
                    | "This is blocked to prevent nested-repo / accidental repo-root modifications."
                    | "git push ssh://git@ssh.github.com:443/<owner>/<repo>.git main"
                    | "(and similarly for fetch/pull)."
                    | "$env:CARGO_TARGET_DIR = '.tmp/cargo-target-tui'; cargo run -- tui"
            );
        if !diagnostic {
            return None;
        }
    }
    None
}

/// A correlated file-tool result records the write independently of any later
/// automatic test. A hash is optional when the post-write cache read fails.
pub(crate) fn file_edit_succeeded(name: &str, content: &str) -> bool {
    file_edit_outcome(name, content) == Some(FileEditOutcome::Changed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FileEditOutcome {
    Changed,
    Unchanged,
    Failed,
}

pub(crate) fn file_edit_outcome(name: &str, content: &str) -> Option<FileEditOutcome> {
    if !matches!(name, "write_file" | "patch_file" | "apply_diff") {
        return None;
    }
    let header = content.trim_start().lines().next().unwrap_or("");
    let changed = match name {
        "write_file" => header.starts_with("OK: wrote '"),
        "patch_file" => header.starts_with("OK: patched '"),
        "apply_diff" => header.starts_with("OK: applied "),
        _ => false,
    };
    if changed {
        Some(FileEditOutcome::Changed)
    } else if header.starts_with("OK: unchanged '") {
        Some(FileEditOutcome::Unchanged)
    } else if header.starts_with("ERROR:") || header.starts_with("ERROR ") {
        Some(FileEditOutcome::Failed)
    } else {
        None
    }
}

/// The runtime prepends its automatic-test status before stdout/stderr. Later
/// success text in test output cannot override the first status or a failed edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutoTestOutcome {
    NotRun,
    Passed,
    Failed,
}

pub(crate) fn auto_test_outcome(name: &str, content: &str) -> AutoTestOutcome {
    if !file_edit_succeeded(name, content) {
        return AutoTestOutcome::NotRun;
    }
    let status = content.lines().find(|line| line.starts_with("[auto-test]"));
    match status {
        Some("[auto-test] ✓ PASSED (exit 0)") => AutoTestOutcome::Passed,
        Some(line)
            if line
                .strip_prefix("[auto-test] ✗ FAILED (exit ")
                .and_then(|value| value.strip_suffix(')'))
                .and_then(|value| value.parse::<i32>().ok())
                .is_some() =>
        {
            AutoTestOutcome::Failed
        }
        // Missing or unrecognized historical status grants no verification.
        _ => AutoTestOutcome::NotRun,
    }
}

pub(crate) fn auto_test_succeeded(name: &str, content: &str) -> bool {
    auto_test_outcome(name, content) == AutoTestOutcome::Passed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwd_uses_the_native_header_including_legacy_history_digests() {
        assert_eq!(
            exec_final_cwd(
                "OK (exit_code: 0)\ncwd: /work\ncwd_after: /work/sub\nstdout:\ncwd_after: /other"
            ),
            Some("/work/sub")
        );
        assert_eq!(
            exec_final_cwd("OK (exit_code: 0)\ncwd: /work\nstdout:\ncwd_after: /other"),
            Some("/work")
        );
        assert_eq!(
            exec_cwd("OK (exit_code: 0)\n[history digest — kept 9/12 lines, 341 chars]\nduration_ms: 12\ncwd: /work"),
            Some("/work"),
        );
        assert_eq!(
            exec_cwd("OK (exit_code: 0)\nduration_ms: 12\ncwd: /work"),
            Some("/work")
        );
        assert_eq!(
            exec_cwd("OK (exit_code: 0)\ncwd: /work  root"),
            Some("/work  root")
        );
        assert_eq!(
            exec_cwd(
                "OK (exit_code: 0)\n[history digest — kept 9/12 lines, 341 chars]\ncwd: /work"
            ),
            Some("/work"),
        );
        assert_eq!(
            exec_cwd("OK (exit_code: 0)\nstdout:\ncwd: /unrelated"),
            None
        );
        assert_eq!(
            exec_cwd(
                "OK (exit_code: 0)\n[history digest — kept x/12 lines, 341 chars]\ncwd: /unrelated"
            ),
            None,
        );
    }

    #[test]
    fn runtime_rejections_are_not_execution_but_failure_and_timeout_may_be() {
        for output in [
            "GOVERNOR BLOCKED\ncommand: sed",
            " REJECTED BY USER\ncommand: sed",
        ] {
            assert!(!exec_may_have_run(output));
        }
        for output in [
            "OK (exit_code: 0)",
            "FAILED (exit_code: 1)",
            "NOTE: command escaped tool_root\nFAILED (exit_code: 0)",
            "error: timed out",
            "OK (exit_code: 0)\nstdout:\nREJECTED BY USER",
        ] {
            assert!(exec_may_have_run(output));
        }
    }

    #[test]
    fn success_requires_the_runtime_header_and_accepts_only_its_pruning_suffix() {
        for output in ["OK (exit_code: 0)", "OK (exit_code: 0) [pruned 5L]\n..."] {
            assert!(exec_succeeded(output), "{output}");
        }
        for output in [
            "FAILED (exit_code: 0)",
            "FAILED (exit_code: 1)\nstdout:\nOK (exit_code: 0)",
            "untrusted stdout says exit_code: 0",
            "OK (exit_code: 0) but actually failed",
            "OK (exit_code: 0) [pruned invalidL]",
        ] {
            assert!(!exec_succeeded(output), "{output}");
        }
    }

    #[test]
    fn confirmed_outcomes_are_distinct_from_unknown_execution_errors() {
        for output in ["OK (exit_code: 0)", "OK (exit_code: 0) [pruned 12L]"] {
            assert_eq!(exec_outcome(output), Some(true));
        }
        for output in [
            "FAILED (exit_code: 1)",
            "FAILED (exit_code: -1)",
            "FAILED (exit_code: 1).\nstderr: test failed",
            "FAILED (exit_code: 1) [pruned 12L]",
            "NOTE: command returned exit_code=0 but was treated as failure.\nreason: reported a failure\n\nFAILED (exit_code: 0)",
            "NOTE: command escaped tool_root and was treated as failure.\nThis is blocked to prevent nested-repo / accidental repo-root modifications.\n\nFAILED (exit_code: 1)",
        ] {
            assert_eq!(exec_outcome(output), Some(false), "{output}");
        }
        for output in [
            "error: command timed out",
            "FAILED (exit_code: unknown)",
            "FAILED (exit_code: 1) [pruned forgedL]",
            "OK (exit_code: 0) unexpected suffix\nFAILED (exit_code: 1)",
            "HINT: advisory only\nstderr: FAILED (exit_code: 1)",
            "HINT: advisory only\nstdout (tail):\nFAILED (exit_code: 1)",
            "⚠ LOGIC ERROR: advisory only",
        ] {
            assert_eq!(exec_outcome(output), None, "{output}");
        }
    }

    #[test]
    fn automatic_test_proof_requires_a_successful_edit_and_its_first_status() {
        for (name, header) in [
            ("write_file", "OK: wrote 'src/lib.rs'"),
            ("patch_file", "OK: patched 'src/lib.rs'"),
            ("apply_diff", "OK: applied diff to 'src/lib.rs'"),
        ] {
            for status in [
                "[auto-test] ✗ FAILED (exit 1)",
                "[auto-test] malformed status",
            ] {
                let content = format!("{header}\n{status}\n[auto-test] ✓ PASSED (exit 0)");
                assert!(file_edit_succeeded(name, &content));
                assert!(!auto_test_succeeded(name, &content));
            }
            assert!(file_edit_succeeded(name, header));
            assert!(!auto_test_succeeded(name, header));
            let passed = format!("{header}\n[auto-test] ✓ PASSED (exit 0)\nFAILED is expected");
            assert!(auto_test_succeeded(name, &passed));
        }
        for (name, content) in [
            (
                "patch_file",
                "Error: failed\n[hash] after=123\n[auto-test] ✓ PASSED (exit 0)",
            ),
            (
                "read_file",
                "[src/lib.rs] (1 lines, 1 bytes)\n[auto-test] ✓ PASSED (exit 0)",
            ),
            ("exec", "OK (exit_code: 0)\n[auto-test] ✓ PASSED (exit 0)"),
            (
                "patch_file",
                "OK: wrote 'src/lib.rs'\n[auto-test] ✓ PASSED (exit 0)",
            ),
        ] {
            assert!(!file_edit_succeeded(name, content));
            assert!(!auto_test_succeeded(name, content));
        }
    }
}
