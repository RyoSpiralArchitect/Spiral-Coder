//! Source surrounding a negative subprocess assertion reached by the original test.
use crate::file_tools::read_range::fresh_full_body;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
pub(super) struct ProcessRejection {
    assertion_line: usize,
    observed_returncode: i32,
    source_start_line: usize,
    source: String,
    following_assertions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    earlier_acceptance_source: Option<SourceWindow>,
    guidance: &'static str,
}

#[derive(Debug, Serialize)]
struct SourceWindow {
    start_line: usize,
    source: String,
}

fn process_call(line: &str, process: &str) -> bool {
    line.trim().split_once('=').is_some_and(|(assigned, rhs)| {
        assigned.trim() == process
            && rhs.trim().starts_with("subprocess.run(")
            && rhs.trim_end().ends_with(')')
            && line.len() <= 320
    })
}

fn executable_operand(line: &str) -> Option<&str> {
    let (_, rhs) = line.split_once('=')?;
    let args = rhs.trim_start().strip_prefix("subprocess.run([")?;
    let first = args.split_once([',', ']'])?.0.trim();
    let value = first.trim_matches(['\'', '"']);
    (!value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b)))
    .then_some(first)
}

fn earlier_acceptance(
    lines: &[&str],
    before: usize,
    process: &str,
    executable: &str,
) -> Option<SourceWindow> {
    for i in (before.saturating_sub(32)..before).rev() {
        let line = lines[i].trim();
        if line.starts_with("def ") || line.starts_with("async def ") || line.starts_with("class ")
        {
            break;
        }
        let Some(args) = line
            .strip_prefix("self.assertEqual(")
            .and_then(|s| s.strip_suffix(')'))
        else {
            continue;
        };
        let Some((operand, rest)) = args.split_once(',') else {
            continue;
        };
        let zero = rest.split(',').next()?.trim();
        if operand.trim() != format!("{process}.returncode")
            || zero != "0"
            || i == 0
            || lines[i].len() > 320
            || !process_call(lines[i - 1], process)
            || executable_operand(lines[i - 1]) != Some(executable)
        {
            continue;
        }
        let indent = lines[i].len() - lines[i].trim_start().len();
        if lines[i - 1].len() - lines[i - 1].trim_start().len() != indent {
            continue;
        }
        let mut start = i - 1;
        while start > 0 && i - start <= 5 {
            let previous = lines[start - 1];
            let body = previous.trim_start();
            if body.is_empty() || previous.len() > 320 || body.starts_with("self.assert") {
                break;
            }
            if previous.len() - body.len() != indent {
                if body.starts_with("for ") || body.starts_with("if ") || body.starts_with("with ")
                {
                    start -= 1;
                }
                break;
            }
            start -= 1;
        }
        return Some(SourceWindow {
            start_line: start + 1,
            source: lines[start..=i].join("\n"),
        });
    }
    None
}

pub(super) fn project(
    case: &str,
    path: &str,
    output: &str,
    root: &Path,
    read: &str,
) -> Option<ProcessRejection> {
    let method = case.rsplit_once('.')?.1;
    let digest = crate::tui::agent::failure_diagnostics::retained_digest_lines(output)?;
    let [header, frame, "AssertionError: 0 == 0"] = digest.as_slice() else {
        return None;
    };
    if *header != format!("FAIL: {method} ({case})") {
        return None;
    }
    let (file, location) = frame
        .trim()
        .strip_prefix("File \"")?
        .split_once("\", line ")?;
    if Path::new(file) != Path::new(path) && Path::new(file) != root.join(path) {
        return None;
    }
    let (number, name) = location.split_once(", in ")?;
    if name != method {
        return None;
    }
    let assertion_line = number.parse::<usize>().ok()?;
    let index = assertion_line.checked_sub(1)?;
    let body =
        fresh_full_body(path, read).or_else(|| fresh_full_body(root.join(path).to_str()?, read))?;
    let lines: Vec<_> = body.lines().collect();
    let assertion = *lines.get(index)?;
    let indent = &assertion[..assertion.len() - assertion.trim_start().len()];
    let expression = assertion
        .trim()
        .strip_prefix("self.assertNotEqual(")?
        .strip_suffix(')')?;
    let (operand, zero) = expression.split_once(',')?;
    let process = operand.trim().strip_suffix(".returncode")?;
    let mut bytes = process.bytes();
    if zero.trim() != "0"
        || !bytes
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        || !bytes.all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return None;
    }
    let previous = index.checked_sub(1)?;
    let same_block = |line: &str| {
        line.strip_prefix(indent)
            .is_some_and(|rest| !rest.is_empty() && !rest.starts_with(char::is_whitespace))
    };
    let call = lines[previous];
    if !same_block(call) || !process_call(call, process) || assertion.len() > 320 {
        return None;
    }
    let mut start = previous;
    while start > 0 && previous - start < 4 {
        let line = lines[start - 1];
        if !same_block(line) || line.len() > 240 || line.trim_start().starts_with("self.assert") {
            break;
        }
        start -= 1;
    }
    let stdout = format!("{process}.stdout");
    let stderr = format!("{process}.stderr");
    let following_assertions = lines[index + 1..]
        .iter()
        .take(3)
        .take_while(|line| {
            same_block(line)
                && line.len() <= 200
                && line.trim_start().starts_with("self.assert")
                && (line.contains(&stdout) || line.contains(&stderr))
        })
        .map(|line| line.trim().to_owned())
        .collect();
    Some(ProcessRejection {
        assertion_line,
        observed_returncode: 0,
        source_start_line: start + 1,
        source: lines[start..=index].join("\n"),
        following_assertions,
        earlier_acceptance_source: executable_operand(call)
            .and_then(|executable| earlier_acceptance(&lines, start, process, executable)),
        guidance: "The original check reached the quoted assertion and the process returned zero. Identify the altered input and where the program accepts it. An earlier excerpt shows the same executable expression in source. Check its runtime binding, subcommand and setup before using that assertion as a positive control. The following stream assertions describe expected behavior. Rerun the original check after editing to measure the exit and streams.",
    })
}
