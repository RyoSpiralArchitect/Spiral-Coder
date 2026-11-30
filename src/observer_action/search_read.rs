//! A search that would stall the Coder can still identify a file worth reading.
use crate::tui::{
    agent,
    suggestion::{self, ObserverSuggestionEnvelope, ObserverSuggestionKind},
};
use serde_json::{json, Value};

/// Runs only after normal schema, diagnosis and confidence checks. Check metadata
/// under the tool root, but leave opening the file to the ordinary Coder tool.
pub(super) fn resolve(
    env: &mut ObserverSuggestionEnvelope,
    messages: &[Value],
    test: Option<&str>,
    root: Option<&str>,
    remaining: Option<usize>,
    grounded: bool,
) -> Option<String> {
    let primary = suggestion::primary_suggestion(env)?;
    if primary.suggested_tool.as_deref() != Some("search_files") || primary.confidence < 0.75 {
        return None;
    }
    let args = &primary.suggested_args;
    let problem = agent::advisory_observation::block(messages, test, root, "search_files", args)?;
    let path = args["dir"]
        .as_str()
        .and_then(|path| crate::task_scope::relative_path(path, root));
    let file = path.as_deref().filter(|path| {
        let Some(root) = root.and_then(|p| std::path::Path::new(p).canonicalize().ok()) else {
            return false;
        };
        root.join(path)
            .canonicalize()
            .ok()
            .is_some_and(|p| p.starts_with(&root) && p.is_file())
    });
    let Some(path) = file else {
        return Some(format!("The Coder's current observation gate would block this search. Choose a bounded read of a known file or another admissible action. {problem}"));
    };
    let search = args["pattern"].as_str().unwrap_or_default();
    let read = json!({"path":path,"start_line":1,"end_line":crate::file_tools::read_range::MAX_RANGE_LINES});
    let mut alternative = env.clone();
    let action = &mut alternative.suggestions[0];
    action.kind = ObserverSuggestionKind::Read;
    action.suggested_tool = Some("read_file".into());
    action.suggested_args = read.clone();
    let route = format!("The search is blocked in the current recovery stage. Inspect the first bounded window of {path} for {search:?}. Its location in this file is still unverified.");
    if grounded {
        action.reason.push(' ');
        action.reason.push_str(&route);
    } else {
        action.reason = route;
    }
    alternative.summary = format!("Inspect {path} for {search:?} with a bounded read.");
    alternative.quickest_check.clear();
    alternative.why_this_first.clear();
    alternative.fallback.clear();
    alternative.response_contract.note.clear();
    let raw = serde_json::to_string(&alternative).expect("read advice serializes");
    if let Some(issue) = super::validate_advice(&raw, messages, test, root, remaining)
        .or_else(|| agent::advisory_observation::block(messages, test, root, "read_file", &read))
    {
        return Some(format!("The search and the bounded read of {path} are both blocked. Use the existing evidence or choose a different admissible action. {issue}"));
    }
    *env = alternative;
    None
}
