use super::ObserverResponseMode;

/// Parse one authored decision at the start of the Coder reply. Only a labeled
/// decision may follow structured planning. A provider may echo the contract's
/// tag name around its answer, but the attributed input template is not an answer.
pub(crate) fn explicit_response_decision(text: &str) -> Option<ObserverResponseMode> {
    let leading = text.trim_start_matches(['\r', '\n']);
    let mut rest = leading;
    while let Some(tag) = ["plan", "think", "reflect", "impact", "realize"]
        .into_iter()
        .find(|tag| rest.starts_with(&format!("<{tag}>")))
    {
        let (_, after) = rest.split_once(&format!("</{tag}>"))?;
        rest = after.trim_start_matches(['\r', '\n']);
    }

    let mut lines = rest.lines().filter(|line| !line.trim().is_empty());
    let header = lines.next()?.trim_end();
    let mut closing = match header.to_ascii_lowercase().as_str() {
        "<observer_response>" => Some("</observer_response>"),
        "<observer_response_contract>" => Some("</observer_response_contract>"),
        _ => None,
    };
    let decision_line = if closing.is_some() || header.eq_ignore_ascii_case("[Observer response]") {
        lines.next()?
    } else if rest == leading {
        header
    } else {
        return None;
    };
    let (key, value) = decision_line.split_once(':')?;
    if !key.eq_ignore_ascii_case("decision") {
        return None;
    }
    let decision = match value.trim().to_ascii_lowercase().as_str() {
        "accept" => ObserverResponseMode::Accept,
        "override" => ObserverResponseMode::Override,
        "defer" => ObserverResponseMode::Defer,
        _ => return None,
    };

    for line in lines {
        let line = line.trim();
        if closing.is_some_and(|expected| line.eq_ignore_ascii_case(expected)) {
            closing = None;
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("<observer_response")
            || lower.starts_with("</observer_response")
            || lower.starts_with("[observer response]")
            || lower
                .split_once(':')
                .is_some_and(|(key, _)| matches!(key.trim_end(), "decision" | "observer_response"))
        {
            return None;
        }
    }
    closing.is_none().then_some(decision)
}
