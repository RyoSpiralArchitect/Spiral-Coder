//! Bounded, one-based inclusive line reads. Only a complete rendering is a snapshot.
use serde::Deserialize;
use serde_json::Value;
use std::{io::Read, path::Path};

pub(crate) const MAX_RANGE_LINES: usize = 200;

/// Read one complete regular UTF-8 file under a canonical workspace directory.
pub(crate) fn bounded_workspace_text(workspace: &Path, path: &str, limit: u64) -> Option<String> {
    let target = workspace.join(path).canonicalize().ok()?;
    if !target.starts_with(workspace) {
        return None;
    }
    let metadata = target.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    let mut body = String::new();
    std::fs::File::open(target)
        .ok()?
        .take(limit.saturating_add(1))
        .read_to_string(&mut body)
        .ok()?;
    (body.len() as u64 <= limit).then_some(body)
}

#[derive(Debug, Deserialize, serde::Serialize)]
pub(crate) struct ReadRequest {
    pub path: String,
    pub start_line: Option<usize>,
    pub end_line: Option<usize>,
}

impl ReadRequest {
    pub(crate) fn overlong(&self) -> bool {
        let start = self.start_line.unwrap_or(1);
        start > 0
            && self
                .end_line
                .is_some_and(|end| end.saturating_sub(start) >= MAX_RANGE_LINES)
    }

    pub(crate) fn first_window(&self) -> Option<Value> {
        let start = self.start_line.unwrap_or(1);
        self.overlong().then(|| serde_json::json!({"path":self.path,"start_line":start,"end_line":start.saturating_add(MAX_RANGE_LINES-1)}))
    }

    pub(crate) fn is_range(&self) -> bool {
        self.start_line.is_some() || self.end_line.is_some()
    }

    pub(crate) fn execute(&self, base: Option<&str>) -> (String, bool) {
        if !self.is_range() {
            return super::tool_read_file(&self.path, base);
        }
        match self.read_range(base) {
            Ok(text) => (text, false),
            Err(error) => (format!("ERROR reading '{}': {error}", self.path), true),
        }
    }

    pub(crate) fn bounds(&self) -> anyhow::Result<(usize, usize)> {
        let start = self.start_line.unwrap_or(1);
        let first_end = start.saturating_add(MAX_RANGE_LINES - 1);
        let end = self.end_line.unwrap_or(first_end);
        anyhow::ensure!(
            start > 0 && end >= start,
            "use one-based lines with end_line >= start_line"
        );
        if self.overlong() {
            anyhow::bail!(
                "read at most {MAX_RANGE_LINES} lines per call. Requested {start} through {end} inclusive ({} lines). For the first window use start_line={start}, end_line={first_end}. The remaining window begins at {}.",
                end - start + 1,
                first_end + 1
            );
        }
        Ok((start, end))
    }

    fn read_range(&self, base: Option<&str>) -> anyhow::Result<String> {
        let (start, end) = self.bounds()?;
        let path = super::resolve_safe_path(&self.path, base)?;
        let content = std::fs::read_to_string(path)?;
        let lines: Vec<&str> = content.split_inclusive('\n').collect();
        anyhow::ensure!(
            start <= lines.len(),
            "start_line {start} is beyond EOF ({} lines)",
            lines.len()
        );
        let end = end.min(lines.len());
        let selected: String = lines[start - 1..end].concat();
        let truncated = selected.chars().count() > super::MAX_READ_CHARS;
        if start == 1 && end == lines.len() && !truncated {
            // Canonical full-read output from these exact bytes, without a
            // second disk read. Bounds remain in the unchanged native call.
            let guidance = if self.path.ends_with(".json") {
                super::json_repair::guidance(&content)
            } else {
                String::new()
            };
            return Ok(format!(
                "[{}] ({} lines, {} bytes)\n{content}{guidance}",
                self.path,
                lines.len(),
                content.len()
            ));
        }
        let shown: String = selected.chars().take(super::MAX_READ_CHARS).collect();
        let note = if truncated {
            "\n[…truncated — requested range exceeds 8000 characters; narrow the range. For a single long line use exec or an exact JSON patch.]"
        } else {
            ""
        };
        Ok(format!(
            "[{}] ({} lines, {} bytes) [range: lines {start}-{end}; partial file]\n{shown}{note}",
            self.path,
            lines.len(),
            content.len()
        ))
    }
}

/// Recognize only a native range header that agrees with the correlated call.
/// Pruning may append its normal marker but cannot change the requested bounds.
pub(crate) fn matches_range_header(arguments: &str, header: &str) -> bool {
    let Ok(request) = serde_json::from_str::<ReadRequest>(arguments) else {
        return false;
    };
    if !request.is_range() {
        return false;
    }
    let Ok((start, end)) = request.bounds() else {
        return false;
    };
    let Some(rest) = header.strip_prefix(&format!("[{}] (", request.path)) else {
        return false;
    };
    let Some((total, rest)) = rest.split_once(" lines, ") else {
        return false;
    };
    let Ok(total) = total.parse::<usize>() else {
        return false;
    };
    let Some((bytes, suffix)) = rest.split_once(" bytes)") else {
        return false;
    };
    if bytes.parse::<usize>().is_err() || start > total {
        return false;
    }
    let expected = format!(" [range: lines {start}-{}; partial file]", end.min(total));
    suffix
        .strip_prefix(&expected)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(" [pruned "))
}

pub(crate) fn execute_args(args: &Value, base: Option<&str>) -> (String, bool) {
    match serde_json::from_value::<ReadRequest>(args.clone()) {
        Ok(request) => request.execute(base),
        Err(error) => (format!("ERROR: invalid read_file arguments: {error}"), true),
    }
}

pub(crate) fn header_counts<'a>(path: &str, header: &'a str) -> Option<(usize, usize, &'a str)> {
    let header = header.strip_prefix(&format!("[{path}] ("))?;
    let (lines, header) = header.split_once(" lines, ")?;
    let (bytes, suffix) = header.split_once(" bytes)")?;
    Some((lines.parse().ok()?, bytes.parse().ok()?, suffix))
}

pub(crate) fn complete_body<'a>(
    path: &str,
    body: &'a str,
    lines: usize,
    bytes: usize,
) -> Option<&'a str> {
    let exact = body.get(..bytes)?;
    // Native full reads are bounded to 8000 characters. Byte/line counts bind
    // the snapshot to its header without banning marker-like user file text.
    if exact.chars().count() > super::MAX_READ_CHARS || exact.lines().count() != lines {
        return None;
    }
    let suffix = &body[bytes..];
    let json_guidance = path.ends_with(".json")
        && suffix.starts_with("\n[JSON append guidance — diagnostic only]\n")
        && serde_json::from_str::<Value>(exact).is_ok();
    (suffix.is_empty() || json_guidance).then_some(exact)
}

/// Only a fresh, complete native rendering can confirm a held patch.
/// Use the declared byte boundary so file text cannot introduce an appendix.
pub(crate) fn fresh_full_body<'a>(path: &str, output: &'a str) -> Option<&'a str> {
    let (header, body) = output.split_once('\n')?;
    let (lines, bytes, "") = header_counts(path, header)? else {
        return None;
    };
    let source = complete_body(path, body, lines, bytes)?;
    let suffix = &body[bytes..];
    (header == format!("[{path}] ({lines} lines, {bytes} bytes)")
        && (suffix.is_empty() || suffix == super::json_repair::guidance(source)))
    .then_some(source)
}

/// A header identifies the requested window. Only its retained complete lines
/// can supply a diagnostic read of a specific source location.
pub(crate) fn covers_line(arguments: &str, output: &str, line: usize) -> bool {
    let Ok(request) = serde_json::from_str::<ReadRequest>(arguments) else {
        return false;
    };
    let Some((header, body)) = output.split_once('\n') else {
        return false;
    };
    let Some((total, _, suffix)) = header_counts(&request.path, header) else {
        return false;
    };
    let (start, end) = if suffix.is_empty() {
        (1, total)
    } else if suffix.ends_with("; partial file]") && matches_range_header(arguments, header) {
        let Ok((start, end)) = request.bounds() else {
            return false;
        };
        (start, end.min(total))
    } else {
        return false;
    };
    if !(start..=end).contains(&line) {
        return false;
    }
    if suffix.is_empty() && fresh_full_body(&request.path, output).is_some() {
        return true;
    }
    if let Some((shown, _)) = body.rsplit_once("\n[…truncated — ") {
        if shown.chars().count() == super::MAX_READ_CHARS {
            return line - start < shown.bytes().filter(|&byte| byte == b'\n').count();
        }
    }
    !suffix.is_empty()
        && body.lines().count() == end - start + 1
        && body.chars().count() <= super::MAX_READ_CHARS
}

/// Both successful partial reads and truncated prefixes are useful observations,
/// but neither permits replacement of the whole existing file.
pub(crate) fn full_snapshot(text: &str) -> bool {
    text.starts_with('[')
        && !text.lines().next().unwrap_or("").contains("[range:")
        && !text.contains("\n[…truncated — ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_late_lines_without_repeating_the_truncated_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let text = (1..=1000)
            .map(|n| format!("line {n}: 日本語\r\n"))
            .collect::<String>();
        std::fs::write(dir.path().join("large.txt"), &text).unwrap();
        let base = dir.path().to_str();
        let (prefix, failed) = super::super::tool_read_file("large.txt", base);
        assert!(!failed);
        assert!(!full_snapshot(&prefix));
        let args = json!({"path":"large.txt","start_line":997,"end_line":1005});
        let (range, failed) = execute_args(&args, base);
        assert!(!failed, "{range}");
        assert!(range.contains("[range: lines 997-1000; partial file]"));
        assert_eq!(
            range.split_once('\n').unwrap().1,
            text.split_inclusive('\n').skip(996).collect::<String>()
        );
        assert!(!full_snapshot(&range));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("large.txt")).unwrap(),
            text
        );
    }

    #[test]
    fn coverage_requires_the_complete_line_in_the_correlated_output() {
        let dir = tempfile::tempdir().unwrap();
        let source = format!("before\n{}\nafter", "字".repeat(8001));
        std::fs::write(dir.path().join("a.rs"), source).unwrap();
        let base = dir.path().to_str();
        let full = json!({"path":"a.rs"});
        let (prefix, false) = execute_args(&full, base) else {
            panic!("read failed")
        };
        assert!(covers_line(&full.to_string(), &prefix, 1));
        assert!(!covers_line(&full.to_string(), &prefix, 2));
        let range = json!({"path":"a.rs","start_line":2,"end_line":3});
        let (clipped, false) = execute_args(&range, base) else {
            panic!("range failed")
        };
        assert!(!covers_line(&range.to_string(), &clipped, 2));
        let exact = json!({"path":"a.rs","start_line":3,"end_line":3});
        let (line, false) = execute_args(&exact, base) else {
            panic!("line failed")
        };
        assert!(covers_line(&exact.to_string(), &line, 3));
        assert!(!covers_line(&range.to_string(), &line, 3));
    }

    #[test]
    fn validates_ranges_and_preserves_the_original_full_read_contract() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a"), "one\ntwo\nlast").unwrap();
        let base = dir.path().to_str();
        for args in [
            json!({"path":"a","start_line":0}),
            json!({"path":"a","start_line":2,"end_line":1}),
            json!({"path":"a","start_line":4}),
            json!({"path":"a","start_line":1,"end_line":201}),
            json!({"path":"a","start_line":"2"}),
            json!({"path":"a","start_line":-1}),
            json!({"path":"../a","start_line":1}),
        ] {
            assert!(execute_args(&args, base).1, "{args}");
        }
        let (full, failed) = execute_args(&json!({"path":"a"}), base);
        assert!(!failed);
        assert!(full_snapshot(&full));
        assert_eq!(full, super::super::tool_read_file("a", base).0);
        assert!(execute_args(&json!({"path":"a","start_line":3}), base)
            .0
            .ends_with("last"));
    }

    #[test]
    fn only_an_untruncated_range_covering_every_byte_is_a_full_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_str();
        for (name, body) in [
            ("a", "one\r\n日本語\r\nlast"),
            ("a.json", "{\"cases\": []}\n"),
        ] {
            std::fs::write(dir.path().join(name), body).unwrap();
            let (full, failed) =
                execute_args(&json!({"path":name,"start_line":1,"end_line":200}), base);
            assert!(!failed);
            assert!(full_snapshot(&full));
            assert_eq!(full, super::super::tool_read_file(name, base).0);
        }
        for (body, start, end) in [
            ("one\ntwo\n".into(), 2, 2),
            ("x".repeat(8001), 1, 1),
            ("a\n".repeat(201), 1, 200),
        ] {
            std::fs::write(dir.path().join("a"), body).unwrap();
            let (partial, failed) =
                execute_args(&json!({"path":"a","start_line":start,"end_line":end}), base);
            assert!(!failed);
            assert!(!full_snapshot(&partial));
        }
    }
}
