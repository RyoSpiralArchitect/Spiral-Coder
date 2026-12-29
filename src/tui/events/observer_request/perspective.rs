//! Keep the role cue with the request, including a reconnect to that request.
use crate::observer_action::{diagnostic::Output, strategy};
use crate::tui::agent::current_evidence;
use crate::work_budget::Cue;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Perspective {
    #[default]
    Standard,
    ReviewAttempt,
    Remind,
    Refocus,
}

impl Perspective {
    pub(super) fn with_cue(self, cue: Cue) -> Self {
        match cue {
            Cue::Normal => self,
            Cue::Remind => Self::Remind,
            Cue::Refocus => Self::Refocus,
        }
    }

    pub(super) fn for_packet(packet: &Value, output: Output, reason: &str) -> Self {
        if output == Output::General
            && reason != "blocked_terminal_diagnosis"
            && !strategy::needs_handoff(packet)
            && current_evidence::has_current_rejected_edit(packet)
        {
            Self::ReviewAttempt
        } else {
            Self::Standard
        }
    }

    pub(super) fn system(self, language: &str) -> String {
        let role = if self == Self::Standard {
            ""
        } else {
            "\nYou are observing how the Coder tackles the task. The Coder is the actor. You are the observer, including when the Coder follows your earlier advice. Speak to the Coder from outside that attempt."
        };
        let cue = match self {
            Self::Standard | Self::ReviewAttempt => "",
            Self::Remind => "\nSeparate the human rule from the Coder's hypothesis. Check both against a native result. Give the Coder the concrete comparison in the first reason.",
            Self::Refocus => "\nReset your review. Treat even your last recommendation as a hypothesis. Separate the human rule, the Coder's assumption and the measured result. Find one valid counterexample that separates two explanations. In the first reason include the concrete contrast and say what result would reverse your advice. Preserve the required next action and uncertainty.",
        };
        format!(
            "You are Observer in next-action assist mode.\n\
Consider the task objective, retained history, outstanding evidence and remaining requests.\n\
Recommend one feasible next step or a handoff for a future continuation.{role}{cue}\n\n\
[Language]\n{language}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_current_failed_edit_changes_a_general_review() {
        let packet = json!({"execution_evidence":{"actions":[{
            "tool":"apply_diff","freshness":"current","executed":true,
            "edit_outcome":"failed","succeeded":false
        },{"tool":"read_file","freshness":"current","executed":true}]}});
        let general = |p: &Value| Perspective::for_packet(p, Output::General, "incomplete_task");
        assert_eq!(general(&packet), Perspective::ReviewAttempt);
        let mut exhausted = packet.clone();
        exhausted["work_budget"] = json!({"next_coder_turn":"exhausted"});
        assert_eq!(general(&exhausted), Perspective::Standard);
        for (field, value) in [
            ("freshness", json!("before_mutation")),
            ("freshness", json!("superseded")),
            ("edit_outcome", json!("changed")),
            ("edit_outcome", Value::Null),
            ("succeeded", json!(true)),
            ("executed", json!(false)),
        ] {
            let mut other = packet.clone();
            other["execution_evidence"]["actions"][0][field] = value;
            assert_eq!(general(&other), Perspective::Standard);
        }
        for (output, reason) in [
            (Output::General, "blocked_terminal_diagnosis"),
            (Output::Diagnostic, "verification_failure"),
            (Output::TestReview, "authored_test_review"),
        ] {
            assert_eq!(
                Perspective::for_packet(&packet, output, reason),
                Perspective::Standard
            );
        }
        let base = Perspective::Standard.system("日本語");
        let review = general(&packet).system("日本語");
        let mut lines: Vec<_> = review.split('\n').collect();
        assert!(lines.remove(3).contains("The Coder is the actor."));
        assert_eq!(lines.join("\n"), base);
        assert!(review.ends_with("\n\n[Language]\n日本語"));
    }
}
