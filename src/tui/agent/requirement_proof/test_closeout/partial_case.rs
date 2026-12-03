//! A declared case can have a current test and an explicitly untested subcase.
use super::*;

/// The first field lists quoted test functions. A separate semicolon-delimited
/// field must name the missing subcase and end with the literal marker.
fn citations(value: &str) -> Option<Vec<&str>> {
    let mut names = Vec::new();
    let mut fields = value.trim_start();
    loop {
        let (name, tail) = fields.strip_prefix('`')?.split_once('`')?;
        if name.trim().is_empty() {
            return None;
        }
        names.push(name);
        let tail = tail.trim_start();
        if let Some(rest) = tail.strip_prefix(';') {
            fields = rest;
            break;
        }
        fields = tail.strip_prefix(',')?.trim_start();
    }
    let has_gap = fields.split(';').any(|field| {
        field.trim().strip_suffix(": none").is_some_and(|label| {
            label.chars().any(char::is_alphanumeric) && !label.chars().any(char::is_control)
        })
    });
    (has_gap && !fields.contains('`')).then_some(names)
}

fn linked_tests<'a>(
    contract: &'a Contract,
    key: &str,
    root: Option<&str>,
) -> BTreeMap<&'a str, Vec<String>> {
    // Declared case labels cannot contain a slash, but requirement IDs can.
    let id = key.rsplit_once(" / ").map(|(id, _)| id);
    contract
        .requirements
        .iter()
        .filter(|r| Some(r.id.as_str()) == id)
        .flat_map(|r| &r.artifacts)
        .filter(|a| matches!(a.kind, ArtifactKind::Test))
        .filter_map(|a| {
            let path = a.path.trim_start_matches("./");
            Some((path, current_tests(root, path)?))
        })
        .collect()
}

pub(super) fn validate(
    contract: &Contract,
    key: &str,
    row: &str,
    root: Option<&str>,
) -> anyhow::Result<bool> {
    let Some(named) = citations(row) else {
        return Ok(false);
    };
    let current = linked_tests(contract, key, root);
    for name in named {
        anyhow::ensure!(current.values().flatten().any(|test| cites(name, test)),
            "Partial coverage for {key} cites `{name}`, which is not a current test function in its linked test artifacts");
    }
    Ok(true)
}

fn simple_name(name: &str) -> &str {
    name.trim_end_matches("()")
        .rsplit([':', '.'])
        .next()
        .unwrap_or(name)
}

/// Remember the citations made while a case was explicitly partial. Removing
/// the gap clause cannot turn the same unchanged citation into coverage.
pub(super) fn open(
    contract: &Contract,
    keys: &BTreeSet<String>,
    messages: &[Value],
    entries: Option<&BTreeMap<String, String>>,
    root: Option<&str>,
) -> BTreeSet<String> {
    let mut open = BTreeSet::new();
    let mut previous: BTreeMap<&String, BTreeMap<String, usize>> = BTreeMap::new();
    let mut edits = BTreeMap::new();
    for (step, (call, result)) in
        crate::tui::agent::recovery_focus::correlated_results(messages).enumerate()
    {
        let text = result["content"].as_str().unwrap_or("");
        if crate::execution_evidence::file_edit_succeeded(&call.name, text) {
            let path = serde_json::from_str::<Value>(&call.arguments)
                .ok()
                .and_then(|args| crate::task_scope::relative_path(args["path"].as_str()?, root));
            if let Some(path) = path {
                edits.insert(path, step);
            }
            continue;
        }
        if call.name != "done"
            || !(text == "OK: blocked"
                || text.starts_with("GOVERNOR BLOCKED\n\n[Declared test cases]"))
        {
            continue;
        }
        let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
            continue;
        };
        let Some(old) = args["summary"].as_str().and_then(coverage_entries) else {
            continue;
        };
        let report = &result["blocked_report"];
        let recorded = report["remaining_test_cases"].as_array();
        // Older mixed-obligation handoffs omitted remaining_test_cases. Recover
        // only partial rows preserved by both sides of a native accepted report.
        let legacy_rows = if recorded.is_none()
            && report["remaining_acceptance"]
                .as_array()
                .is_some_and(|v| !v.is_empty())
        {
            report["summary"].as_str().and_then(coverage_entries)
        } else {
            None
        };
        for key in keys {
            if text == "OK: blocked"
                && !recorded.is_some_and(|cases| cases.iter().any(|case| case == key.as_str()))
                && !legacy_rows
                    .as_ref()
                    .is_some_and(|rows| rows.get(key) == old.get(key))
            {
                continue;
            }
            if let Some(names) = old.get(key).and_then(|row| citations(row)) {
                let prior = previous.entry(key).or_default();
                for name in names {
                    prior.insert(simple_name(name).to_owned(), step);
                }
            }
        }
    }
    for key in keys {
        let row = entries
            .and_then(|entries| entries.get(key))
            .map_or("", String::as_str);
        if citations(row).is_some() {
            open.insert(key.clone());
        } else if let Some(prior) = previous.get(key) {
            let named = backticked(row);
            let tests = linked_tests(contract, key, root);
            let all_current = named
                .iter()
                .all(|name| tests.values().flatten().any(|test| cites(name, test)));
            let fresh = named.iter().any(|name| {
                prior.get(simple_name(name)).is_none_or(|step| {
                    tests.iter().any(|(path, names)| {
                        edits.get(*path).is_some_and(|edit| edit > step)
                            && names.iter().any(|test| cites(name, test))
                    })
                })
            });
            if !(all_current && fresh) {
                open.insert(key.clone());
            }
        }
    }
    open
}
