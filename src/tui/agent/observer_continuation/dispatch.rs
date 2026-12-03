//! The offer is created by the validated handoff route, never from transcript text.
use crate::streaming::{provider_metadata, ToolCallData};
use crate::tui::suggestion::{self, ObserverSuggestionEnvelope, ObserverSuggestionKind};
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub(crate) struct Dispatch {
    name: String,
    arguments: Value,
    source: &'static str,
}

#[derive(Debug)]
pub(crate) struct Selection {
    pub call: ToolCallData,
    pub receipt: Value,
}

/// A bare decision must open the Coder's reply. A labeled response block
/// may also follow structured planning.
fn accepts(text: &str) -> bool {
    let leading = text.trim_start_matches(['\r', '\n']);
    let mut rest = leading;
    loop {
        let Some(tag) = ["plan", "think", "reflect", "impact", "realize"]
            .into_iter()
            .find(|tag| rest.starts_with(&format!("<{tag}>")))
        else {
            break;
        };
        let Some((_, after)) = rest.split_once(&format!("</{tag}>")) else {
            return false;
        };
        rest = after.trim_start_matches(['\r', '\n']);
    }
    let mut lines = rest.lines().filter(|line| !line.trim().is_empty());
    let Some(header) = lines.next() else {
        return false;
    };
    let header = header.trim_end();
    let xml = header.eq_ignore_ascii_case("<observer_response>");
    let labeled = xml || header.eq_ignore_ascii_case("[Observer response]");
    let decision_line = if labeled {
        lines.next()
    } else {
        (rest == leading).then_some(header)
    };
    let Some(decision) = decision_line.and_then(|line| line.split_once(':')) else {
        return false;
    };
    if !decision.0.eq_ignore_ascii_case("decision")
        || !decision.1.trim().eq_ignore_ascii_case("accept")
    {
        return false;
    }
    let mut closed = !xml;
    for line in lines {
        let line = line.trim();
        if xml && !closed && line.eq_ignore_ascii_case("</observer_response>") {
            closed = true;
        } else if line.split_once(':').is_some_and(|(key, _)| {
            let key = key.trim_end();
            key.eq_ignore_ascii_case("decision") || key.eq_ignore_ascii_case("observer_response")
        }) || line.to_ascii_lowercase().starts_with("[observer response]")
            || line.eq_ignore_ascii_case("<observer_response>")
            || line.eq_ignore_ascii_case("</observer_response>")
        {
            return false;
        }
    }
    closed
}

impl Dispatch {
    pub(crate) fn from_advice(envelope: &ObserverSuggestionEnvelope) -> Option<Self> {
        let primary = suggestion::primary_suggestion(envelope)?;
        if !(0.75..=1.0).contains(&primary.confidence)
            || !matches!(
                primary.kind,
                ObserverSuggestionKind::Edit
                    | ObserverSuggestionKind::Read
                    | ObserverSuggestionKind::Search
                    | ObserverSuggestionKind::Verify
            )
        {
            return None;
        }
        Some(Self {
            name: primary.suggested_tool.clone()?,
            arguments: primary.suggested_args.clone(),
            source: envelope.action_source(),
        })
    }

    pub(crate) fn select(
        &self,
        text: &str,
        calls: &[ToolCallData],
        offered_tools: &Value,
        finish_reason: &str,
        base_url: &str,
        fresh_call_id: &str,
    ) -> Result<Option<Selection>, &'static str> {
        if !accepts(text) {
            return Ok(None);
        }
        if !matches!(finish_reason, "stop" | "tool_calls") {
            return Err("The provider did not finish the accepted response.");
        }
        let offered = offered_tools.as_array().and_then(|tools| {
            tools.iter().find(|tool| {
                tool["type"] == "function" && tool["function"]["name"] == self.name.as_str()
            })
        });
        if !offered.is_some_and(|tool| {
            suggestion::offered_args_match(&self.arguments, &tool["function"]["parameters"])
        }) {
            return Err("The accepted action is unavailable in this Coder turn's tool schema.");
        }
        if calls
            .iter()
            .any(|call| crate::tui::agent::native_arguments::rejection(call).is_some())
        {
            return Err("The provider supplied an incomplete or malformed tool call.");
        }
        let exact = |call: &ToolCallData| {
            call.name == self.name
                && serde_json::from_str::<Value>(&call.arguments)
                    .is_ok_and(|args| args == self.arguments)
        };
        let original = calls.iter().find(|call| exact(call));
        let signed = calls.iter().any(|call| !call.can_rewrite());
        if (signed || provider_metadata::is_google_endpoint(base_url))
            && !(calls.len() == 1 && original.is_some())
        {
            return Err("The provider requires its own unchanged tool call for this selection.");
        }
        let call = if let Some(call) = original {
            call.clone()
        } else {
            if fresh_call_id.is_empty() || calls.iter().any(|call| call.id == fresh_call_id) {
                return Err("The selected call needs a distinct native call ID.");
            }
            ToolCallData {
                id: fresh_call_id.to_owned(),
                name: self.name.clone(),
                arguments: self.arguments.to_string(),
                thought_signature: None,
            }
        };
        let first = calls.first();
        let receipt = json!({
            "source":self.source, "selected_call_id":call.id, "selected_tool":call.name,
            "provider_call_count":calls.len(), "provider_first_id":first.map(|c| &c.id),
            "provider_first_tool":first.map(|c| &c.name), "provider_first_exact":first.is_some_and(exact),
            "discarded_calls":calls.len() - usize::from(original.is_some()),
        });
        Ok(Some(Selection { call, receipt }))
    }
}

/// A native-generated ID must not collide with a saved call or an unselected
/// call in this very response (providers may recycle IDs between requests).
pub(in crate::tui::agent) fn fresh_id(history: &[Value], raw: &[ToolCallData]) -> String {
    let mut suffix = history.len();
    loop {
        let candidate = format!("observer-{suffix}");
        if !raw.iter().any(|call| call.id == candidate)
            && !history
                .iter()
                .flat_map(|m| m["tool_calls"].as_array().into_iter().flatten())
                .any(|call| call["id"] == candidate.as_str())
        {
            return candidate;
        }
        suffix += 1;
    }
}

/// Keep provenance on the selected native assistant row, including when an
/// ordinary governor refuses its execution before the loop appends that row.
pub(in crate::tui::agent) struct TranscriptReceipt {
    pub start: usize,
    pub data: Value,
}

impl TranscriptReceipt {
    pub(super) fn row(&self, history: &[Value]) -> Option<usize> {
        history
            .get(self.start..)?
            .iter()
            .position(|msg| {
                msg["role"] == "assistant"
                    && msg["tool_calls"][0]["id"] == self.data["selected_call_id"]
            })
            .map(|offset| self.start + offset)
    }
}

#[cfg(test)]
mod tests;
