//! Preserve observed runner counts before display truncation. These are report
//! facts, never execution success, acceptance proof or a semantic code oracle.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Runner {
    Unittest,
    Libtest,
    TuiReplay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Counts {
    runner: Runner,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tests_run: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passed: Option<u64>,
    failure_events: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    errors: Option<u64>,
    skipped: u64,
}

fn tail(source: &str) -> &str {
    if source.len() <= 64 * 1024 {
        return source;
    }
    let mut start = source.len() - 64 * 1024;
    while !source.is_char_boundary(start) {
        start += 1;
    }
    source[start..]
        .split_once('\n')
        .map_or("", |(_, tail)| tail)
}

fn unittest_summary(run: &str, status: &str) -> Option<Counts> {
    let words: Vec<_> = run.split_whitespace().collect();
    if words.len() != 5
        || words[0] != "Ran"
        || !matches!(words[2], "test" | "tests")
        || words[3] != "in"
    {
        return None;
    }
    words[4].strip_suffix('s')?.parse::<f64>().ok()?;
    let tests_run: u64 = words[1].parse().ok()?;
    let mut counts = Counts {
        runner: Runner::Unittest,
        tests_run: Some(tests_run),
        passed: None,
        failure_events: 0,
        errors: Some(0),
        skipped: 0,
    };
    if status == "OK" {
        counts.passed = Some(tests_run);
        return Some(counts);
    }
    let fields = status
        .strip_prefix("FAILED (")
        .or_else(|| status.strip_prefix("OK ("))?
        .strip_suffix(')')?;
    let mut seen = std::collections::BTreeSet::new();
    for field in fields.split(", ") {
        let (key, value) = field.split_once('=')?;
        if !seen.insert(key) {
            return None;
        }
        let value = value.parse().ok()?;
        match key {
            "failures" => counts.failure_events = value,
            "errors" => counts.errors = Some(value),
            "skipped" => counts.skipped = value,
            _ => return None, // expected/unexpected successes need distinct semantics
        }
    }
    let failed = counts.failure_events > 0 || counts.errors != Some(0);
    if !failed {
        counts.passed = Some(tests_run.checked_sub(counts.skipped)?);
    }
    (failed == status.starts_with("FAILED (")).then_some(counts)
}

fn libtest(line: &str) -> Option<Counts> {
    let body = line
        .strip_prefix("test result: ok. ")
        .or_else(|| line.strip_prefix("test result: FAILED. "))?;
    let fields: Vec<_> = body.split("; ").collect();
    if fields.len() != 6 || !fields[5].starts_with("finished in ") {
        return None;
    }
    let number = |field: &str, suffix: &str| field.strip_suffix(suffix)?.parse::<u64>().ok();
    let passed = number(fields[0], " passed")?;
    let failed = number(fields[1], " failed")?;
    let skipped = number(fields[2], " ignored")?;
    number(fields[3], " measured")?;
    number(fields[4], " filtered out")?;
    if (failed == 0) != line.starts_with("test result: ok.") {
        return None;
    }
    Some(Counts {
        runner: Runner::Libtest,
        tests_run: None,
        passed: Some(passed),
        failure_events: failed,
        errors: None,
        skipped,
    })
}

fn parse(stdout: &str, stderr: &str) -> Option<Counts> {
    // A bounded excerpt cannot establish that earlier suites were absent.
    if stdout.len() > 64 * 1024 || stderr.len() > 64 * 1024 {
        return None;
    }
    let mut summaries = Vec::new();
    let mut candidates = 0;
    for stream in [stdout, stderr] {
        let lines: Vec<_> = tail(stream)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        for (index, line) in lines.iter().enumerate() {
            if line.starts_with("Ran ") {
                candidates += 1;
                if let Some(counts) = lines
                    .get(index + 1)
                    .and_then(|status| unittest_summary(line, status))
                {
                    summaries.push(counts);
                }
            } else if line.starts_with("test result: ") {
                candidates += 1;
                if let Some(counts) = libtest(line) {
                    summaries.push(counts);
                }
            }
        }
    }
    // Multiple suites, partial output and unknown formats stay unknown. Never
    // add counts, infer passed methods from subtest failures, or treat absent as 0.
    (candidates == 1 && summaries.len() == 1).then(|| summaries.remove(0))
}

pub(super) fn capture(mut message: Value, stdout: &str, stderr: &str) -> Value {
    if let Some(counts) = parse(stdout, stderr) {
        message["test_counts"] = serde_json::to_value(counts).expect("counts serialize");
    }
    message
}

/// Replay prints its completed aggregate on stderr even when the display
/// drops stderr from a successful exec. Other commands cannot supply it.
pub(super) fn capture_exec(
    mut message: Value,
    command: &str,
    stdout: &str,
    stderr: &str,
    success: bool,
) -> Value {
    use super::exec_classification::{commands, is_required_harness_check, HarnessCheck};
    if !is_required_harness_check(command, HarnessCheck::Replay) {
        return capture(message, stdout, stderr);
    }
    if stderr.len() > 64 * 1024 || !commands(command).is_some_and(|chain| chain.len() == 1) {
        return message;
    }
    let mut summaries = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("[tui-replay] summary: "));
    if let Some(summary) = summaries.next().filter(|_| summaries.next().is_none()) {
        if let Some(counts) = replay_summary(summary, success) {
            message["test_counts"] = json!(counts);
        }
    }
    message
}

fn replay_summary(summary: &str, success: bool) -> Option<Counts> {
    let (ratio, report) = summary.split_once(" passed, report=")?;
    if !report.ends_with("/report.json") && !report.ends_with("\\report.json") {
        return None;
    }
    let (passed, total) = ratio.split_once('/')?;
    let passed = passed.parse::<u64>().ok()?;
    let total = total.parse::<u64>().ok()?;
    let failed = total.checked_sub(passed)?;
    (total > 0 && success == (failed == 0)).then_some(Counts {
        runner: Runner::TuiReplay,
        tests_run: Some(total),
        passed: Some(passed),
        failure_events: failed,
        errors: None,
        skipped: 0,
    })
}

/// Only structured native test receipts can make a reproduced baseline eligible for a new iteration.
pub(super) fn failed_tests_at(message: &Value, workspace: &str) -> bool {
    message["role"] == "tool"
        && message["content"]
            .as_str()
            .and_then(crate::execution_evidence::exec_cwd)
            == Some(workspace)
        && serde_json::from_value::<Counts>(message["test_counts"].clone())
            .is_ok_and(|c| c.failure_events > 0 && c.tests_run.is_none_or(|n| n > 0))
}

pub(super) fn facts(root: &str, messages: &[Value], test_cmd: Option<&str>) -> Vec<Value> {
    let messages = crate::task_origin::current_task_messages(messages);
    // The execution packet counts every tool row, even one with no matching call.
    let results: Vec<_> = messages.iter().filter(|m| m["role"] == "tool").collect();
    super::report_outcomes::selected_checks(root, messages, test_cmd)
        .iter()
        .map(|check| {
            let counts = check
                .result_step
                .and_then(|step| step.checked_sub(1))
                .and_then(|index| results.get(index))
                .filter(|message| message["tool_call_id"].as_str() == check.call_id.as_deref())
                .and_then(|message| {
                    serde_json::from_value::<Counts>(message["test_counts"].clone()).ok()
                });
            json!({"phase":check.phase,"command":check.command,"status":check.status,
            "call_id":check.call_id,"counts":counts})
        })
        .collect()
}

#[cfg(test)]
mod receipt_tests {
    use super::*;

    const REPLAY: &str =
        "spiral-coder --provider openai tui-replay --spec .spiral-coder/tui_replay.json";

    #[test]
    fn counts_follow_the_selected_result_when_a_call_id_repeats() {
        let root = "Repair the replay case and report before and after check results.";
        let check_call = json!({
            "role":"assistant",
            "tool_calls":[{"id":"replay-1","function":{
                "name":"exec","arguments":json!({"command":REPLAY}).to_string()
            }}]
        });
        let before = capture_exec(
            json!({"role":"tool","tool_call_id":"replay-1","content":"FAILED (exit_code: 1)\ncwd: /work"}),
            REPLAY,
            "",
            "[tui-replay] summary: 4/5 passed, report=/work/before/report.json\n",
            false,
        );
        let after = capture_exec(
            json!({"role":"tool","tool_call_id":"replay-1","content":"OK (exit_code: 0)\ncwd: /work"}),
            REPLAY,
            "",
            "[tui-replay] summary: 5/5 passed, report=/work/after/report.json\n",
            true,
        );
        let messages = [
            json!({"role":"user","content":root}),
            check_call.clone(),
            before,
            json!({"role":"tool","tool_call_id":"orphan","content":"No matching invocation"}),
            json!({"role":"assistant","tool_calls":[{"id":"edit","function":{
                "name":"patch_file","arguments":json!({
                    "path":".spiral-coder/tui_replay.json","search":"old","replace":"new"
                }).to_string()
            }}]}),
            json!({"role":"tool","tool_call_id":"edit","content":"OK: patched '.spiral-coder/tui_replay.json'"}),
            check_call,
            after,
        ];
        let facts = facts(root, &messages, Some(REPLAY));
        assert_eq!(
            facts,
            [
                json!({"phase":"Before","command":REPLAY,"status":"FAILED","call_id":"replay-1",
                    "counts":{"runner":"tui_replay","tests_run":5,"passed":4,"failure_events":1,"skipped":0}}),
                json!({"phase":"After","command":REPLAY,"status":"PASSED","call_id":"replay-1",
                    "counts":{"runner":"tui_replay","tests_run":5,"passed":5,"failure_events":0,"skipped":0}})
            ]
        );
        assert!(issues("Before: 4/5 passed. After: 5/5 passed.", &facts).is_empty());
        assert!(!issues("Before: 5/5 passed. After: 5/5 passed.", &facts).is_empty());
    }

    #[test]
    fn captures_native_replay_counts_with_a_windows_report_path() {
        let message =
            json!({"role":"tool","tool_call_id":"replay-1","content":"OK (exit_code: 0)"});
        let stderr = concat!(
            r"[tui-replay] summary: 5/5 passed, report=C:\workspace\.spiral-coder\tmp\report.json",
            "\r\n"
        );
        let captured = capture_exec(message.clone(), REPLAY, "", stderr, true);
        assert_eq!(
            captured["test_counts"],
            json!({"runner":"tui_replay","tests_run":5,"passed":5,"failure_events":0,"skipped":0})
        );
        let wrong_basename = stderr.replace("report.json", "old-report.json");
        assert!(capture_exec(message, REPLAY, "", &wrong_basename, true)
            .get("test_counts")
            .is_none());
    }
}

fn number(word: &str) -> Option<u64> {
    if word == "no" {
        return Some(0);
    }
    word.parse().ok().or_else(|| {
        [
            "zero",
            "one",
            "two",
            "three",
            "four",
            "five",
            "six",
            "seven",
            "eight",
            "nine",
            "ten",
            "eleven",
            "twelve",
            "thirteen",
            "fourteen",
            "fifteen",
            "sixteen",
            "seventeen",
            "eighteen",
            "nineteen",
            "twenty",
        ]
        .iter()
        .position(|candidate| *candidate == word)
        .map(|n| n as u64)
    })
}

fn count_field(word: &str) -> Option<&'static str> {
    match word {
        "tests_run" => Some("tests_run"),
        "failure_events" => Some("failure_events"),
        "errors" => Some("errors"),
        "skipped" => Some("skipped"),
        "passed" => Some("passed"),
        _ => None,
    }
}

fn words_with_spans(text: &str) -> Vec<(&str, usize, usize)> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        if c.is_ascii_alphanumeric() || c == '_' {
            start.get_or_insert(index);
        } else if let Some(start) = start.take() {
            words.push((&text[start..index], start, index));
        }
    }
    words
}

/// Bounded English before/baseline and after/final count assertions. This does
/// not claim to understand arbitrary prose, code behavior or unlabelled numbers.
pub(super) fn issues(summary: &str, facts: &[Value]) -> Vec<String> {
    let mut segments = Vec::new();
    let (mut raw, mut prose) = (String::new(), String::new());
    let mut quoted = false;
    for c in summary.chars().chain(std::iter::once('\n')) {
        if c == '`' {
            quoted = !quoted;
        }
        if !quoted && matches!(c, '.' | '!' | '?' | ';' | '\n') {
            segments.push((std::mem::take(&mut raw), std::mem::take(&mut prose)));
        } else {
            raw.push(c);
            if !quoted && c != '`' {
                prose.push(c);
            } else {
                // Keep byte offsets aligned with raw exact command citations.
                prose.extend(std::iter::repeat_n(' ', c.len_utf8()));
            }
        }
    }
    let mut issues = Vec::new();
    for (raw, sentence) in segments {
        let lower = sentence.to_ascii_lowercase();
        let spans = words_with_spans(&lower);
        let words: Vec<_> = spans.iter().map(|(word, _, _)| *word).collect();
        // A phase prefix owns the following count claims until another prefix
        // appears. Explicitly joined adjacent prefixes share a claim
        // ("Before and after: 0 failures" must be true for both receipts).
        let claims = count_claims(&lower, &spans);
        let mut scopes: Vec<(usize, usize, Vec<&str>)> = Vec::new();
        let mut last_phase: Option<usize> = None;
        for (index, word) in words.iter().enumerate() {
            let phase = match *word {
                "before" | "baseline" => "Before",
                "after" | "final" => "After",
                _ => continue,
            };
            let joined = last_phase.is_some_and(|previous| {
                matches!(
                    lower[spans[previous].2..spans[index].1].trim(),
                    "and" | "&" | "/"
                )
            });
            last_phase = Some(index);
            if let Some((_, _, phases)) = scopes.last_mut() {
                if joined {
                    if !phases.contains(&phase) {
                        phases.push(phase);
                    }
                    continue;
                }
            }
            if let Some((_, end, _)) = scopes.last_mut() {
                *end = index;
            }
            scopes.push((index, words.len(), vec![phase]));
        }
        for (start, end, phases) in scopes {
            let clause_end = spans.get(end).map_or(raw.len(), |s| s.1);
            let clause = &raw[spans[start].1..clause_end];
            for (_, value, field) in claims.iter().filter(|(i, _, _)| *i >= start && *i < end) {
                for phase in &phases {
                    let mut selected: Vec<_> = facts
                        .iter()
                        .filter(|fact| fact["phase"] == *phase)
                        .collect();
                    let cited: Vec<_> = selected
                        .iter()
                        .copied()
                        .filter(|fact| {
                            fact["command"]
                                .as_str()
                                .is_some_and(|command| clause.contains(&format!("`{command}`")))
                        })
                        .collect();
                    if !cited.is_empty() {
                        selected = cited;
                    }
                    if selected.is_empty()
                        || selected.iter().any(|fact| {
                            let observed = if *field == "failed_tests" {
                                (fact["counts"]["runner"] == "libtest")
                                    .then(|| fact["counts"]["failure_events"].as_u64())
                                    .flatten()
                            } else {
                                fact["counts"][*field].as_u64()
                            };
                            observed != Some(*value)
                        })
                    {
                        issues.push(format!("supported {phase} {field} count: the authored value {value} is not established by the selected native receipts. Use final_answer.check_facts, label the phase, or omit the count; do not infer counts from partial diagnostics or rerun a check merely to repair prose."));
                    }
                }
            }
        }
    }
    issues
}

fn count_claims(lower: &str, spans: &[(&str, usize, usize)]) -> Vec<(usize, u64, &'static str)> {
    let words: Vec<_> = spans.iter().map(|(word, _, _)| *word).collect();
    let mut claims = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let Some(value) = number(word) else {
            continue;
        };
        if i > 0 && matches!(words[i - 1], "not" | "example") {
            continue;
        }
        // Keep native field/value pairs intact. Flattening punctuation and
        // underscores read `tests_run 10, failure_events 14, errors 0` as
        // "10 failures" and "14 errors", falsely rejecting a truthful report.
        let field_first = i.checked_sub(1).and_then(|previous| {
            let separator = lower[spans[previous].2..spans[i].1].trim();
            matches!(separator, "" | ":" | "=")
                .then(|| count_field(words[previous]))
                .flatten()
        });
        let following = |offset| {
            let (_, _, end) = spans.get(i + offset - 1)?;
            let (word, start, _) = spans.get(i + offset)?;
            lower[*end..*start]
                .chars()
                .all(char::is_whitespace)
                .then_some(*word)
        };
        if let Some(previous) = i.checked_sub(1) {
            if lower[spans[previous].2..spans[i].1].trim() == "/"
                && matches!(
                    (following(1), following(2)),
                    (Some("passed"), _)
                        | (Some("test" | "tests" | "case" | "cases"), Some("passed"))
                )
            {
                if let Some(passed) = number(words[previous]) {
                    claims.push((i, passed, "passed"));
                    claims.push((i, value, "tests_run"));
                    continue;
                }
            }
        }
        let field = field_first.or_else(|| match (following(1), following(2)) {
            (Some("failures" | "failure"), _) => Some("failure_events"),
            (Some("failed"), _) => Some("failed_tests"),
            (Some("errors" | "error"), _) => Some("errors"),
            (Some("skipped"), _) => Some("skipped"),
            (Some("passed"), _) => Some("passed"),
            (Some("tests" | "test" | "cases" | "case"), Some("passed")) => Some("passed"),
            (Some("tests" | "test"), Some("failed")) => Some("failed_tests"),
            (Some("tests" | "test"), _) => Some("tests_run"),
            _ => None,
        });
        let Some(field) = field else { continue };
        claims.push((i, value, field));
    }
    claims
}
