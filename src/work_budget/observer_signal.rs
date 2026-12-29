//! Task-local, advisory feedback. A sample is about what was communicated
//! in a particular authored reason, never about whether a model "understood".
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Cue {
    #[default]
    Normal,
    Remind,
    Refocus,
}

impl Cue {
    pub(super) fn is_normal(&self) -> bool {
        *self == Self::Normal
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PatchPreview {
    Changes,
    Unchanged,
    Mismatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Placement {
    Primary,
    SummaryOnly,
    Missing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ObserverSignal {
    pub cue: Cue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch_preview: Option<PatchPreview>,
    /// Two nearby counts are weaker evidence than two distinct predictions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count_operands: Option<Placement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub omitted_count: Option<Placement>,
    /// A named intervention plus both conditional before/after counts.
    /// Absent on older receipts, whose original cue transitions must survive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub omission_control: Option<Placement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeated_flag: Option<Placement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_pair: Option<Placement>,
    /// A separate native note was appended to an already eligible hint.
    pub supplemented: bool,
}

impl ObserverSignal {
    // At most one step per reply. The sum and its verbal equivalent have
    // the same effect. A well-anchored alternative suffices even when the
    // failure supports two different ways to challenge the Coder's premise.
    pub(crate) fn next_cue(self) -> Cue {
        let offered = [
            self.omission_control.or(self.omitted_count),
            self.repeated_flag,
            self.output_pair,
        ];
        let anchored = match self.patch_preview {
            Some(PatchPreview::Mismatch | PatchPreview::Unchanged) => false,
            Some(PatchPreview::Changes) if offered.iter().all(Option::is_none) => true,
            None if offered.iter().all(Option::is_none) => return self.cue,
            _ if offered.contains(&Some(Placement::Primary)) => true,
            // Partial retention merits a reminder but cannot accumulate
            // stronger pressure just because a reply used prose.
            _ if self.omission_control.is_some()
                && [self.count_operands, self.omitted_count]
                    .contains(&Some(Placement::Primary)) =>
            {
                return Cue::Remind;
            }
            _ => false,
        };
        match (self.cue, anchored) {
            (Cue::Normal, false) | (Cue::Refocus, true) => Cue::Remind,
            (_, true) => Cue::Normal,
            (_, false) => Cue::Refocus,
        }
    }
}

impl RequestReceipt {
    fn eligible_observer(&self, index: usize) -> bool {
        self.id == index
            && self.role == "observer"
            && self.status == "completed"
            && self.charge == RequestCharge::Task
            && self.transport_rejection.is_none()
            && self.stream_interruption.is_none()
    }
}

impl WorkState {
    pub(crate) fn observer_cue(&self) -> Cue {
        self.requests
            .iter()
            .enumerate()
            .fold(self.initial_observer_cue, |cue, (index, wire)| {
                match wire.observer_signal {
                    Some(sample) if wire.eligible_observer(index) && sample.cue == cue => {
                        sample.next_cue()
                    }
                    _ => cue,
                }
            })
    }
}

impl WorkBudget {
    pub(crate) fn is_task(&self, task_id: &str) -> bool {
        self.state.lock().unwrap().task_id == task_id
    }

    /// Only a uniquely bound completed wire may influence a later reminder.
    /// No synthetic request, no budget mutation and no credit for a retry.
    pub(crate) fn record_observer_signal(
        &self,
        task_id: &str,
        cursor: usize,
        sample: ObserverSignal,
    ) -> Result<bool> {
        let mut state = self.state.lock().unwrap();
        if state.task_id != task_id || state.observer_cue() != sample.cue {
            return Ok(false);
        }
        let Some([wire]) = state.requests.get_mut(cursor..) else {
            return Ok(false);
        };
        if !wire.eligible_observer(cursor) || wire.observer_signal.is_some() {
            return Ok(false);
        }
        // Keep the live ledger untouched on a failed or stale write.
        let mut updated = state.clone();
        updated.requests[cursor].observer_signal = Some(sample);
        self.persist(&mut updated)?;
        *state = updated;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn proposal(cue: Cue, preview: PatchPreview) -> ObserverSignal {
        ObserverSignal {
            cue,
            patch_preview: Some(preview),
            ..Default::default()
        }
    }

    fn complete(work: &WorkBudget, role: &str) {
        work.begin(role, &json!({})).unwrap().status("completed");
    }

    #[test]
    fn older_count_samples_keep_their_historical_cue_on_reload() {
        for (sum, expected) in [("primary", Cue::Normal), ("missing", Cue::Refocus)] {
            let sample: ObserverSignal = serde_json::from_value(json!({
                "cue":"remind","count_operands":"primary",
                "omitted_count":sum,"supplemented":false
            }))
            .unwrap();
            assert_eq!(sample.omission_control, None);
            assert_eq!(sample.next_cue(), expected);
        }
    }

    #[test]
    fn only_a_single_eligible_request_can_receive_one_measurement() {
        let w = WorkBudget::new("repair", 12, None);
        w.configure(BudgetPolicy {
            transport_repair_limit: 1,
            observer_reserved_requests: 2,
        })
        .unwrap();
        let s = w.snapshot();
        let bad = proposal(Cue::Normal, PatchPreview::Mismatch);
        let record = |n| w.record_observer_signal(&s.task_id, n, bad).unwrap();
        assert!(!record(0));
        complete(&w, "coder");
        assert!(!record(0));
        w.begin("observer", &json!({}))
            .unwrap()
            .interrupted(StreamInterruption::ReadFailed);
        assert!(!record(1));
        complete(&w, "observer");
        assert!(w
            .reject_transport("observer", 2, TransportRejection::ObserverEnvelope)
            .unwrap());
        assert!(!record(2));
        complete(&w, "observer");
        complete(&w, "observer");
        assert!(!record(3));
        assert!(!w.record_observer_signal("other", 4, bad).unwrap());
        let before = w.remaining();
        assert!(record(4));
        assert!(!record(4));
        assert_eq!(before, w.remaining());
        assert_eq!(w.snapshot().observer_cue(), Cue::Remind);
        assert_eq!(w.snapshot().requests.len(), 5);
        assert_eq!(w.snapshot().task_requests(), 4);
        complete(&w, "observer");
        assert!(!record(5));
        assert!(w
            .record_observer_signal(&s.task_id, 5, proposal(Cue::Remind, PatchPreview::Changes))
            .unwrap());
        assert_eq!(w.snapshot().observer_cue(), Cue::Normal);
    }

    #[test]
    fn old_ledgers_reset_and_only_native_continuations_carry_the_prior_level() {
        let root = tempfile::tempdir().unwrap();
        let first = WorkBudget::new("task", 8, None);
        first.protect_task_artifacts(root.path()).unwrap();
        complete(&first, "observer");
        let s = first.snapshot();
        let old_json = serde_json::to_value(&s).unwrap();
        assert!(old_json.get("initial_observer_cue").is_none());
        assert!(old_json["requests"][0].get("observer_signal").is_none());
        let old: WorkState = serde_json::from_value(old_json).unwrap();
        assert_eq!(old.observer_cue(), Cue::Normal);
        first
            .record_observer_signal(
                &s.task_id,
                0,
                proposal(Cue::Normal, PatchPreview::Unchanged),
            )
            .unwrap();
        let s = first.snapshot();
        let path = root.path().join("child.json");
        let child = WorkBudget::new("task", 8, Some(path.clone()));
        assert_eq!(child.snapshot().observer_cue(), Cue::Normal);
        assert!(child
            .inherit_protections(&s, tempfile::tempdir().unwrap().path())
            .is_err());
        assert!(WorkBudget::new("other", 8, None)
            .inherit_protections(&s, root.path())
            .is_err());
        child.inherit_protections(&s, root.path()).unwrap();
        let state = WorkBudget::load("task", path).unwrap().snapshot();
        assert_ne!(s.task_id, state.task_id);
        assert!(state.requests.is_empty());
        assert_eq!(state.observer_cue(), Cue::Remind);
        assert_eq!(state.coder_remaining(), 8);
    }

    #[test]
    fn a_stale_write_cannot_influence_the_active_task_or_the_local_copy() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("work.json");
        let old = WorkBudget::new("task", 12, Some(path.clone()));
        complete(&old, "observer");
        let other = WorkBudget::load("task", path.clone()).unwrap();
        complete(&other, "coder");
        let id = old.snapshot().task_id;
        assert!(old
            .record_observer_signal(&id, 0, proposal(Cue::Normal, PatchPreview::Mismatch))
            .is_err());
        assert_eq!(old.snapshot().observer_cue(), Cue::Normal);
        let actual = WorkBudget::load("task", path).unwrap().snapshot();
        assert_eq!(actual.observer_cue(), Cue::Normal);
        assert_eq!(actual.requests.len(), 2);
    }
}
