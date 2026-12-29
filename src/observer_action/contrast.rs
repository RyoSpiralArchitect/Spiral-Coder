//! One bounded falsification exercise derived from native evidence. It adds
//! no model round trip, new tool, completion gate or permission to write.
use super::{diagnostic::Output, strategy};
use crate::tui::{agent::context_compaction::output_comparison::OutputComparison, suggestion};
use crate::work_budget::{Cue, ObserverSignal, PatchPreview, Placement};
use serde_json::Value;

mod anchors;

#[cfg(test)]
pub(crate) mod tests;

#[derive(Debug)]
struct Omission {
    line: u64,
    field: String,
    label: String,
    explicit: usize,
    missing: usize,
}

#[derive(Debug)]
struct Toggle {
    lines: [u64; 2],
    field: String,
    value: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Review {
    omission: Option<Omission>,
    toggle: Option<Toggle>,
    output: Option<OutputComparison>,
}

fn name(field: &Value) -> Option<String> {
    field.as_str().filter(|s| valid_name(s)).map(str::to_owned)
}

fn valid_name(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Omission {
    fn project(site: &Value) -> Option<Self> {
        let input = &site["assertion"]["input_omissions"];
        let check = &input["if_default"];
        let label = name(&check["value"])?;
        let explicit = input["explicit_at"][&label].as_array()?.len();
        let missing = input["absent_at"].as_array()?.len();
        if explicit == 0
            || missing == 0
            || explicit + missing > 8
            || check["explicit_plus_absent"]
                != format!("{explicit} + {missing} = {}", explicit + missing)
        {
            return None;
        }
        Some(Self {
            line: site["line"].as_u64()?,
            field: name(&input["field"])?,
            label,
            explicit,
            missing,
        })
    }

    fn contrast(&self) -> String {
        let Self {
            line,
            field,
            label,
            explicit,
            missing,
        } = self;
        let total = explicit + missing;
        format!(
            "L{line} {field} may default to {label} ({explicit}+{missing}={total}). \
             In a copy set only omitted {field}={label}. \
             Default predicts {total}->{total} versus explicit-only {explicit}->{total}."
        )
    }
}

impl Toggle {
    fn project(site: &Value) -> Option<Self> {
        let input = &site["assertion"]["repeated_input"];
        let [a, b] = input["row_lines"].as_array()?.as_slice() else {
            return None;
        };
        let lines = [a.as_u64()?, b.as_u64()?];
        if lines[0] >= lines[1] || lines[1] >= site["line"].as_u64()? {
            return None;
        }
        Some(Self {
            lines,
            field: name(&input["field"])?,
            value: input["value"].as_bool()?,
        })
    }

    fn contrast(&self) -> String {
        let Self {
            lines: [a, b],
            field,
            value,
        } = self;
        format!(
            "L{a}/{b} repeat identical calls. Compare {field}={value} vs {field}={} on both rows. \
             Identity alone predicts unchanged repeat handling, a flag gate could change it. \
             Verify producer validity first.",
            !value
        )
    }
}

fn current_failure(packet: &Value, site: &Value) -> bool {
    let Some(id) = site["assertion"]["check_call_id"]
        .as_str()
        .filter(|id| !id.is_empty())
    else {
        return false;
    };
    let Some(actions) = packet["execution_evidence"]["actions"].as_array() else {
        return false;
    };
    let mut same = actions.iter().filter(|a| a["call_id"] == id);
    let Some(action) = same.next() else {
        return false;
    };
    same.next().is_none()
        && action["tool"] == "exec"
        && action["executed"] == true
        && action["freshness"] == "current"
        && action["succeeded"] == false
        && action["arguments"]["command"]
            .as_str()
            .is_some_and(|command| {
                !command.is_empty()
                    && command == packet["task_obligations"]["authored_test_failure"]["check"]
            })
}

fn current_output(packet: &Value) -> Option<OutputComparison> {
    // Only the role-memory projection has established stdout/target order,
    // a source binding and absence of a subsequent mutation or superseding run.
    let obs = &packet["role_history"]["receipts"]["tool_observation"];
    let pair: OutputComparison =
        serde_json::from_value(obs.get("output_comparison")?.clone()).ok()?;
    (obs["later_recorded_edit"] == false
        && obs["comparison_call_id"] == pair.call_id
        && !pair.fields.is_empty()
        && pair
            .fields
            .iter()
            .all(|(k, f)| valid_name(k) && f.observed != f.target))
    .then_some(pair)
}

impl Review {
    pub(crate) fn for_packet(packet: &Value, output: Output, reason: &str) -> Option<Self> {
        let obligations = &packet["task_obligations"];
        if output == Output::TestReview
            || matches!(
                reason,
                "authored_test_review" | "blocked_terminal_diagnosis"
            )
            || strategy::needs_handoff(packet)
            || packet["work_budget"]["next_coder_turn"] != "work"
            || !obligations["report_repair"].is_null()
            || !obligations["required_recheck"].is_null()
            || packet["work_budget"]["verification_handoff"].is_object()
        {
            return None;
        }
        let mut review = Self::default();
        for site in obligations["authored_test_failure"]["sites"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if current_failure(packet, site) {
                review.omission = review.omission.or_else(|| Omission::project(site));
                review.toggle = review.toggle.or_else(|| Toggle::project(site));
            }
        }
        if review.omission.is_none() && review.toggle.is_none() {
            review.output = current_output(packet);
            if review.output.is_none()
                && !(output == Output::General
                    && packet["execution_evidence"]["actions"]
                        .as_array()
                        .is_some_and(|actions| {
                            actions.iter().any(|a| {
                                a["freshness"] == "current"
                                    && a["executed"] == true
                                    && a["tool"] == "read_file"
                                    && a["succeeded"] != false
                            })
                        }))
            {
                return None;
            }
        }
        Some(review)
    }

    fn has_contrast(&self) -> bool {
        self.omission.is_some() || self.toggle.is_some() || self.output.is_some()
    }

    pub(crate) fn prompt(&self) -> String {
        if !self.has_contrast() {
            return "Before proposing an edit, test the Coder's premise against the current read. Check whether the old text matches and name a result that would rule out the edit.\n".to_owned();
        }
        let mut text = String::from(
            "[Observer contrast]\nKeep any required read first. Align the summary with that next action. \
             Include one short untested comparison in suggestions[0].reason. Name one changed input, \
             give both predictions with all else fixed and say which result would reverse your advice. \
             A sum alone cannot separate causes.\n"
        );
        if let Some(t) = &self.toggle {
            text.push_str(&t.contrast());
            text.push('\n');
        }
        if let Some(o) = &self.omission {
            if self.toggle.is_some() {
                text.push_str("If that change is invalid, use this alternative. ");
            }
            text.push_str(&o.contrast());
            text.push('\n');
        }
        if self.output.is_some() {
            text.push_str("Use one output_comparison field as field: observed -> target. Hold other inputs fixed. Pick one valid case where the competing explanations predict different output.\n");
        }
        text
    }

    /// The authored reason is evaluated before grounding or runtime tool
    /// substitution. An appended control never improves the measured result.
    pub(crate) fn assess(
        &self,
        raw: &str,
        cue: Cue,
        patch_preview: Option<PatchPreview>,
        hint: Option<&mut String>,
    ) -> Option<ObserverSignal> {
        if !self.has_contrast() && patch_preview.is_none() {
            return None;
        }
        let authored = suggestion::parse_observer_suggestion_envelope(raw)?;
        let primary = suggestion::primary_suggestion(&authored)?;
        if primary.suggested_tool.is_none() || primary.suggested_tool.as_deref() == Some("done") {
            return None;
        }
        let placement = |matches: &dyn Fn(&str) -> bool| {
            if matches(&primary.reason) {
                Placement::Primary
            } else if matches(&authored.summary) {
                Placement::SummaryOnly
            } else {
                Placement::Missing
            }
        };
        let mut signal = ObserverSignal {
            cue,
            patch_preview,
            count_operands: self
                .omission
                .as_ref()
                .map(|o| placement(&|s| o.operands(s))),
            omitted_count: self.omission.as_ref().map(|o| placement(&|s| o.cited(s))),
            omission_control: self.omission.as_ref().map(|o| placement(&|s| o.control(s))),
            repeated_flag: self.toggle.as_ref().map(|t| placement(&|s| t.cited(s))),
            output_pair: self
                .output
                .as_ref()
                .map(|pair| placement(&|s| anchors::pair(s, pair))),
            supplemented: false,
        };
        if let Some(hint) = hint {
            // Supply missing native questions separately, outside the paired
            // Observer advisory. Never fabricate a proposal or change dispatch.
            let mut notes = Vec::new();
            if let Some(o) = self
                .omission
                .as_ref()
                .filter(|_| signal.omission_control != Some(Placement::Primary))
            {
                notes.push(o.contrast());
            }
            if let Some(t) = self
                .toggle
                .as_ref()
                .filter(|_| signal.repeated_flag != Some(Placement::Primary))
            {
                notes.push(t.contrast());
            }
            if !notes.is_empty() {
                signal.supplemented = true;
                hint.push_str("\n[Native contrasts, untested] Preserve the fixture and required next action. ");
                hint.push_str(&notes.join(" "));
            }
        }
        Some(signal)
    }
}
