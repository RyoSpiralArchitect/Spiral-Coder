//! Bounded, one-based inclusive line reads. Only a complete rendering is a snapshot.
use serde::Deserialize;
use serde_json::Value;
use std::{io::Read, path::Path};

pub(crate) const MAX_RANGE_LINES: usize = 200;
const RANGE_TRUNCATION: &str = "\n[…truncated — requested range exceeds 8000 characters; narrow the range. For a single long line use exec or an exact JSON patch.]";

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
        let note = if truncated { RANGE_TRUNCATION } else { "" };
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

/// Lines delivered by a native read, measured before the Observer's result excerpt is cut.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub(crate) struct ObservedLines {
    pub complete_lines: Option<[usize; 2]>,
    pub file_lines: usize,
    pub truncated: bool,
}

/// A clipped Observer action can show fewer complete lines than the Coder received.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub(crate) struct ReadExcerpt {
    observer_complete_lines: Option<[usize; 2]>,
    coder_complete_lines: Option<[usize; 2]>,
    // Only one pending artifact's continuation is included in an Observer request.
    #[serde(skip)]
    pub(crate) continuation: Option<SourceWindow>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct SourceWindow {
    lines: [usize; 2],
    text: String,
}

impl ReadExcerpt {
    fn from_prefix(lines: Option<[usize; 2]>, body: &str, visible_bytes: usize) -> Option<Self> {
        if visible_bytes >= body.len() {
            return None;
        }
        // When both views stop inside the first line, preserve that fact. An EOF
        // range excerpt can otherwise resemble a complete final line without a newline.
        let Some([first, last]) = lines else {
            return Some(Self {
                observer_complete_lines: None,
                coder_complete_lines: None,
                continuation: None,
            });
        };
        let prefix = body.get(..visible_bytes)?;
        let count = prefix.bytes().filter(|&byte| byte == b'\n').count();
        if count > last - first {
            return None;
        }
        // Start at the beginning of the split line. Only copy complete source lines
        // from this call, excluding native truncation and JSON repair guidance.
        let next = &body[prefix.rfind('\n').map_or(0, |i| i + 1)..];
        let start = first + count;
        let mut bytes = 0;
        let mut copied = 0;
        for line in next.split_inclusive('\n').take((last - start + 1).min(16)) {
            if bytes + line.len() > 1024 {
                break;
            }
            bytes += line.len();
            copied += 1;
        }
        Some(Self {
            observer_complete_lines: count.checked_sub(1).map(|n| [first, first + n]),
            coder_complete_lines: lines,
            continuation: (copied > 0).then(|| SourceWindow {
                lines: [start, start + copied - 1],
                text: next[..bytes].to_owned(),
            }),
        })
    }
}

pub(crate) fn observed_lines(args: &Value, output: &str) -> Option<ObservedLines> {
    observed_read(args, output, output.len()).map(|(lines, _)| lines)
}

/// `excerpt_bytes` is the byte length of the actual UTF-8 prefix in ActionEvidence.result.
pub(crate) fn observed_read(
    args: &Value,
    output: &str,
    excerpt_bytes: usize,
) -> Option<(ObservedLines, Option<ReadExcerpt>)> {
    let source = observed_source(args, output)?;
    let excerpt = ReadExcerpt::from_prefix(
        source.lines.complete_lines,
        source.body,
        excerpt_bytes.saturating_sub(source.body_offset),
    );
    Some((source.lines, excerpt))
}

/// Verified source bytes only; excludes wrappers, truncation notes and JSON guidance.
pub(crate) struct ObservedSource<'a> {
    pub lines: ObservedLines,
    pub body: &'a str,
    pub file_bytes: usize,
    body_offset: usize,
}

pub(crate) fn observed_source<'a>(args: &Value, output: &'a str) -> Option<ObservedSource<'a>> {
    let full_length = output.len();
    let request: ReadRequest = serde_json::from_value(args.clone()).ok()?;
    let (header, body) = output.split_once('\n')?;
    // The native cache wrapper repeats the original header and body.
    let output =
        if let Some(original) = header.strip_suffix(" [⚡ cached — unchanged since last read]") {
            (body.lines().next()? == original).then_some(body)?
        } else {
            output
        };
    let (header, body) = output.split_once('\n')?;
    // Both headers in a cache hit precede the original source bytes.
    let body_offset = full_length - body.len();
    let (total, bytes, suffix) = header_counts(&request.path, header)?;
    let (start, end) = if request.is_range() {
        let (start, end) = request.bounds().ok()?;
        if start > total {
            return None;
        }
        (start, end.min(total))
    } else {
        (1, total)
    };
    let coverage = |complete_lines, truncated, source| ObservedSource {
        lines: ObservedLines {
            complete_lines,
            file_lines: total,
            truncated,
        },
        body: source,
        file_bytes: bytes,
        body_offset,
    };
    if suffix.is_empty() {
        if start != 1 || end != total {
            return None;
        }
        if let Some(source) = fresh_full_body(&request.path, output) {
            return Some(coverage((total > 0).then_some([1, total]), false, source));
        }
        // Clipped range reads always carry their range header.
        if request.is_range() {
            return None;
        }
    } else if !suffix.ends_with("; partial file]")
        || !matches_range_header(&args.to_string(), header)
    {
        return None;
    }

    if let Some((cut, _)) = body.char_indices().nth(super::MAX_READ_CHARS) {
        let (shown, tail) = body.split_at(cut);
        let native_note = if suffix.is_empty() {
            let note = super::full_read_truncation_note(total, shown);
            tail.strip_prefix(&note).is_some_and(|extra| {
                extra.is_empty()
                    || (request.path.ends_with(".json")
                        && extra.starts_with("\n[JSON append guidance — diagnostic only]\n"))
            })
        } else {
            tail == RANGE_TRUNCATION
        };
        if !native_note || shown.len() >= bytes {
            return None;
        }
        let complete = shown.bytes().filter(|b| *b == b'\n').count();
        if complete > end.checked_sub(start)? {
            return None;
        }
        return Some(coverage(
            complete.checked_sub(1).map(|n| [start, start + n]),
            true,
            shown,
        ));
    }
    // A non-EOF window ends at a newline, including when a retained excerpt
    // happens to have the requested number of lines but ends mid-line.
    if suffix.is_empty()
        || body.len() > bytes
        || body.lines().count() != end - start + 1
        || (end < total && !body.ends_with('\n'))
    {
        return None;
    }
    Some(coverage(Some([start, end]), false, body))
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
    fn read_excerpt_uses_range_offsets_and_excludes_native_truncation_guidance() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("rows");
        let args = serde_json::json!({"path":"rows","start_line":3,"end_line":6});
        let read = || execute_args(&args, dir.path().to_str()).0;
        let excerpt = |output: &str| {
            let prefix: String = output.chars().take(2400).collect();
            serde_json::to_value(observed_read(&args, output, prefix.len()).unwrap().1).unwrap()
        };
        std::fs::write(
            &file,
            format!(
                "first\nsecond\nthird\n{}\nfifth\n{}\nseventh",
                "界".repeat(2700),
                "x".repeat(8001)
            ),
        )
        .unwrap();
        let output = read();
        assert_eq!(
            excerpt(&output),
            serde_json::json!({
                "observer_complete_lines":[3,3], "coder_complete_lines":[3,5]
            })
        );
        // The clipped text cuts the *same* long line in both views.
        std::fs::write(
            &file,
            format!("first\nsecond\nthird\n{}\nfifth\nsixth", "界".repeat(9000)),
        )
        .unwrap();
        assert_eq!(excerpt(&read()), Value::Null);
        let eof = serde_json::json!({"path":"rows","start_line":2,"end_line":2});
        std::fs::write(&file, format!("first\n{}", "界".repeat(9000))).unwrap();
        let native = execute_args(&eof, dir.path().to_str()).0;
        let retained: String = native.chars().take(2400).collect();
        let (coder, receipt) = observed_read(&eof, &native, retained.len()).unwrap();
        assert!(coder.truncated && coder.complete_lines.is_none());
        assert_eq!(
            serde_json::to_value(receipt).unwrap(),
            serde_json::json!({
                "observer_complete_lines":null,"coder_complete_lines":null
            })
        );
        // Exactly the same source lines remain visible even when clipping removes native JSON guidance.
        let json = serde_json::json!({"items":[]}).to_string();
        let full = format!(
            "[x.json] (1 lines, {} bytes)\n{json}{}",
            json.len(),
            super::super::json_repair::guidance(&json)
        );
        assert!(observed_read(
            &serde_json::json!({"path":"x.json"}),
            &full,
            full.find(&json).unwrap() + json.len()
        )
        .unwrap()
        .1
        .is_none());
    }

    #[test]
    fn continued_source_is_bounded_to_complete_native_lines_and_excludes_guidance() {
        let source = format!("before\n{}\nlast", "é".repeat(509));
        let excerpt = ReadExcerpt::from_prefix(Some([20, 22]), &source, "before\né".len()).unwrap();
        let quote = excerpt.continuation.unwrap();
        assert_eq!(quote.lines, [21, 22]);
        assert_eq!(quote.text, &source["before\n".len()..]);
        let large = format!("before\n{}\n", "界".repeat(342));
        assert!(
            ReadExcerpt::from_prefix(Some([20, 21]), &large, "before\n界".len())
                .unwrap()
                .continuation
                .is_none()
        );
        let clipped = "one\ntwo\npartial";
        assert_eq!(
            ReadExcerpt::from_prefix(Some([5, 6]), clipped, 2)
                .unwrap()
                .continuation
                .unwrap()
                .text,
            "one\ntwo\n"
        );
    }

    #[test]
    fn observed_lines_follow_the_native_body_through_eof_clipping_and_cache() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("source");
        let read = |args: &Value| {
            let (result, failed) = execute_args(args, root.path().to_str());
            assert!(!failed);
            result
        };
        let full = json!({"path":"source"});
        let range = json!({"path":"source","start_line":2,"end_line":8});
        std::fs::write(&file, "zero\none\nlast").unwrap();
        let result = read(&range);
        let observed = observed_lines(&range, &result).unwrap();
        assert_eq!(observed.complete_lines, Some([2, 3]));
        assert!(!observed.truncated);
        let header = result.lines().next().unwrap();
        let cached = format!("{header} [⚡ cached — unchanged since last read]\n{result}");
        assert_eq!(
            observed_lines(&range, &cached).unwrap().complete_lines,
            Some([2, 3])
        );
        assert!(observed_lines(&range, &format!("{header} [pruned 4L]\none")).is_none());
        assert!(observed_lines(&range, "[source] (3 lines, 12 bytes)\nshort").is_none());
        assert!(observed_lines(&range, "REJECTED BY USER").is_none());

        std::fs::write(&file, format!("zero\none\n{}\nend", "界".repeat(8001))).unwrap();
        for (args, complete) in [(&full, [1, 2]), (&range, [2, 2])] {
            let result = read(args);
            let observed = observed_lines(args, &result).unwrap();
            assert_eq!(observed.complete_lines, Some(complete));
            assert!(observed.truncated);
            assert_eq!(observed.file_lines, 4);
        }
        std::fs::write(&file, "x".repeat(8001)).unwrap();
        let single = observed_lines(&full, &read(&full)).unwrap();
        assert!(single.truncated && single.complete_lines.is_none());
        std::fs::write(&file, "").unwrap();
        let empty = observed_lines(&full, &read(&full)).unwrap();
        assert!(!empty.truncated && empty.complete_lines.is_none() && empty.file_lines == 0);
    }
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
