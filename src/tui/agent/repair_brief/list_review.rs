//! A vocabulary comparison, never a coverage or completion decision. Only
//! compare the original prose with submitted text from changed source edits.
use super::ExecutionPacket;
use crate::execution_evidence::FileEditOutcome;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Serialize)]
pub(super) struct Review {
    quoted_items_without_distinct_word_matches: Vec<String>,
    instruction: &'static str,
}

// Only a short, standalone first list of complete prose items. Do not select
// examples inside code, paths, or partial items continued on another line.
fn prose_list(root: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let mut bytes = 0;
    for line in root.split("<task_requirements>").next()?.lines() {
        if line.trim().is_empty() && !items.is_empty() {
            break;
        }
        if super::super::prose_context::is_fence_line(line) {
            return None;
        }
        if let Some(item) = line.strip_prefix("- ") {
            bytes += item.len();
            if items.len() >= 8 || bytes > 1536 || item.split_whitespace().count() < 5 {
                return None;
            }
            items.push(item);
        } else if !items.is_empty() {
            return None;
        }
    }
    (items.len() >= 2).then_some(items)
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|s| (4..=48).contains(&s.len()))
        .map(str::to_ascii_lowercase)
}

pub(super) fn project(
    root: &str,
    evidence: &ExecutionPacket,
    sources: &[String],
) -> Option<Review> {
    let items = prose_list(root)?;
    let mut edited = BTreeSet::new();
    let mut budget = 32_768usize;
    for action in &evidence.actions {
        let args = &action.arguments;
        if action.executed != Some(true)
            || action.edit_outcome != Some(FileEditOutcome::Changed)
            || !args["path"]
                .as_str()
                .is_some_and(|p| sources.iter().any(|s| s == p.trim_start_matches("./")))
        {
            continue;
        }
        let text = match action.tool.as_str() {
            "apply_diff" => args["diff"].as_str()?,
            "patch_file" => args["replace"].as_str()?,
            _ => return None,
        };
        budget = budget.checked_sub(text.len())?;
        for line in text.lines() {
            if action.tool == "patch_file" || (line.starts_with('+') && !line.starts_with("+++ ")) {
                edited.extend(words(line));
            }
        }
    }
    if edited.is_empty() {
        return None;
    }
    let sets: Vec<BTreeSet<_>> = items.iter().map(|s| words(s).collect()).collect();
    let mut unmatched = Vec::new();
    let mut any_match = false;
    for (item, set) in items.iter().zip(&sets) {
        let mut distinct = set
            .iter()
            .filter(|word| sets.iter().filter(|s| s.contains(*word)).count() == 1)
            .peekable();
        distinct.peek()?;
        if distinct.any(|word| edited.contains(word)) {
            any_match = true;
        } else {
            unmatched.push((*item).to_owned());
        }
    }
    (any_match && !unmatched.is_empty()).then_some(Review {
        quoted_items_without_distinct_word_matches: unmatched,
        instruction: "Review these original list items against the observed branches and a discriminating test. Their distinct words did not appear in source additions or replacements. Wording can differ. This is a reading cue only. Verify every item independently, including those with matches.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::agent::evidence_packet;
    use serde_json::json;

    const RULES: &str = "Fix routing.\n\n- Reject invalid region names for the route.\n- Keep archived folders on fallback paths.\n\nAllowed paths only:\n- src/main.rs";

    #[test]
    fn only_a_contrast_in_executed_source_edits_yields_quoted_human_text() {
        let sources = vec!["src/main.rs".into()];
        let mut rows = vec![json!({"role":"user","content":RULES})];
        let add = |rows: &mut Vec<_>,
                   id: &str,
                   name: &str,
                   arguments: serde_json::Value,
                   result: &str| {
            rows.extend([json!({"role":"assistant","tool_calls":[{"id":id,"function":{"name":name,"arguments":arguments.to_string()}}]}),
                json!({"role":"tool","tool_call_id":id,"content":result})]);
        };
        let review = |m: &[_]| project(RULES, &evidence_packet::project(m, None), &sources);
        add(
            &mut rows,
            "a",
            "patch_file",
            json!({"path":"src/main.rs","replace":"region"}),
            "GOVERNOR BLOCKED",
        );
        add(
            &mut rows,
            "b",
            "patch_file",
            json!({"path":"docs.md","replace":"archived"}),
            "OK: patched 'docs.md'",
        );
        assert!(review(&rows).is_none());
        add(
            &mut rows,
            "c",
            "apply_diff",
            json!({"path":"./src/main.rs","diff":"@@\n-old_fallback\n+validate_region()\n // archived"}),
            "OK: applied 1/1 hunk(s) to './src/main.rs'",
        );
        assert_eq!(
            review(&rows)
                .unwrap()
                .quoted_items_without_distinct_word_matches,
            ["Keep archived folders on fallback paths."]
        );
        add(
            &mut rows,
            "d",
            "patch_file",
            json!({"path":"src/main.rs","replace":"new_fallback()"}),
            "OK: patched 'src/main.rs'",
        );
        assert!(review(&rows).is_none());
    }

    #[test]
    fn ambiguous_or_oversized_lists_are_absent() {
        for task in [
            format!("~~~rs\n{RULES}"),
            format!("<task_requirements>\n{RULES}"),
            RULES.replace("folders", "folders\n  and files"),
            RULES.replace("folders", &"x".repeat(1537)),
            "Allowed paths only:\n- src/main.rs\n- docs/help.md".to_string(),
            "- Only one item is present.".to_string(),
        ] {
            assert!(prose_list(&task).is_none());
        }
    }
}
