//! Bind a diagnostic to the most recent repeated, source-attributed measurement.
use super::{comparison, receipts, unchanged};
use crate::file_tools::read_range::fresh_full_body;
use crate::fixture_input_probe::{identifier, Args};
use crate::tui::agent::check_catalog::Check;
use ring::digest::{digest, SHA256};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub(crate) struct InputProbe {
    pub(crate) check: Check,
    pub(super) comparison_call_id: String,
    #[serde(skip)]
    pub(super) control: std::collections::BTreeMap<String, i64>,
    previous_comparison_call_id: String,
    source_edit_count: usize,
    documentation_edit_count: usize,
    pub(crate) input_label: String,
    #[serde(skip)]
    covered_source: Option<(String, usize)>,
}

impl InputProbe {
    pub(crate) fn covers_read(&self, args: &Value) -> bool {
        self.covered_source.as_ref().is_some_and(|(path, lines)| {
            let start = args.get("start_line").map_or(Some(1), Value::as_u64);
            let end = args.get("end_line").map_or(Some(u64::MAX), Value::as_u64);
            args["path"]
                .as_str()
                .is_some_and(|p| p.trim_start_matches("./") == path)
                && start
                    .zip(end)
                    .is_some_and(|(a, b)| a > 0 && a <= *lines as u64 && b >= a)
        })
    }
}

#[cfg(not(windows))]
fn shell_program(program: &str) -> String {
    format!("'{}'", program.replace('\'', "'\\''"))
}

#[cfg(windows)]
fn shell_program(program: &str) -> String {
    format!("& '{}'", program.replace('\'', "''"))
}

pub(crate) fn project(messages: &[Value], root: Option<&str>) -> Option<InputProbe> {
    let root = root?;
    let task = crate::task_origin::current_task_messages(messages);
    task.iter()
        .rev()
        .filter(|r| r.pointer("/recovery_focus/comparison").is_some())
        .nth(1)?;
    let results = receipts(task);
    let frame = comparison(task, &results, Some(root))?;
    let change = unchanged::interval(task, &results, &frame)?;
    let (path, line) = frame.assertion_site.as_ref()?;
    let obs = &frame.observation;
    let read = results
        .iter()
        .find(|r| Some(r.call.id.as_str()) == obs["read_call_id"].as_str())?;
    let body = fresh_full_body(path, read.row["content"].as_str()?)?;
    if !body.contains("TemporaryDirectory(") || !body.contains("subprocess.run(") {
        return None;
    }
    let binding = &obs["source_bound_operands"];
    let mut header = binding["capture"].as_str()?.lines();
    let method = header
        .next()?
        .strip_prefix("Focused unittest: ")?
        .strip_suffix(" tests: 1")?;
    let label = header.next()?.strip_prefix("Assertion input label: ")?;
    let local = binding["stdout_operand"]["expression"]
        .as_str()?
        .strip_prefix("json.loads(")?
        .strip_suffix(".stdout)")?;
    if header.next().is_some()
        || !method.split('.').all(identifier)
        || !Args::valid_label(label)
        || !identifier(local)
        || !method.starts_with(&format!("{}.", path.strip_suffix(".py")?.replace('/', ".")))
    {
        return None;
    }
    let check = obs["check"].as_str()?;
    let (interpreter, _) = check.split_once(" -m unittest ")?;
    let mut words = interpreter.split_ascii_whitespace();
    let python = words.next()?;
    if !matches!(python, "python" | "python3") {
        return None;
    }
    let mut flags = String::from("B");
    for flag in words {
        for c in flag.strip_prefix('-')?.chars() {
            if !"BSu".contains(c) {
                return None;
            }
            if !flags.contains(c) {
                flags.push(c);
            }
        }
    }
    let delta = frame.current?;
    if delta.fields.is_empty()
        || delta.fields.len() > 16
        || !delta.fields.keys().all(|s| identifier(s))
    {
        return None;
    }
    // The disposable experiment compares integer counters and requires an
    // integer baseline for every selected field.
    let control: std::collections::BTreeMap<_, _> = delta
        .fields
        .iter()
        .map(|(k, v)| Some((k.clone(), v.integers()?.0)))
        .collect::<Option<_>>()?;
    let fields = control
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ");
    let sha = digest(&SHA256, body.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let args = format!(
        "probe-fixture-input {python} {flags} {method} {line} {label} {local} {sha} {fields}"
    );
    let id = format!(
        "input-probe:{:016x}",
        crate::tui::agent::hash_text(&format!("{} {args}", delta.call_id))
    );
    let program = std::env::current_exe().ok()?;
    let command = format!("{} {args}", shell_program(program.to_str()?));
    let edit_index = results
        .iter()
        .find(|r| r.call.id == change.edit_call_id)?
        .index;
    let covered_source = results.iter().rev().find_map(|r| {
        if r.index <= edit_index || r.call.name != "read_file" {
            return None;
        }
        let args: Value = serde_json::from_str(&r.call.arguments).ok()?;
        if args["path"].as_str()? != change.path {
            return None;
        }
        let body = fresh_full_body(&change.path, r.row["content"].as_str()?)?;
        let current = crate::file_tools::read_range::bounded_workspace_text(
            std::path::Path::new(root),
            &change.path,
            body.len() as u64,
        )?;
        (current == body).then(|| (change.path.clone(), body.lines().count()))
    });
    Some(InputProbe {
        check: Check { id, command },
        comparison_call_id: delta.call_id,
        control,
        previous_comparison_call_id: change.previous_comparison_call_id.into(),
        source_edit_count: change.source_edit_count,
        documentation_edit_count: change.documentation_edit_count,
        input_label: label.into(),
        covered_source,
    })
}
