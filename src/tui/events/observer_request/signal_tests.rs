use super::*;
use crate::observer_action::contrast::tests::{example, response};
use crate::observer_action::diagnostic::Output;
use crate::work_budget::{Cue, Placement, WorkBudget};
use serde_json::json;

fn start(app: &mut App) -> String {
    let packet = example();
    let (prompt, output) = crate::tui::events::observer_assist::next_action_request(
        &packet,
        "en",
        "verification_failure",
    );
    assert_eq!(output, Output::Diagnostic);
    assert!(prompt.contains("[Observer contrast]") && prompt.contains("required_diagnostic_read"));
    let request =
        ObserverAssistRequest::new(app, prompt).for_packet(&packet, output, "verification_failure");
    let system = request.perspective.system("English");
    app.observer_assist_request = Some(request);
    system
}

fn reply(app: &mut App, raw: &str) {
    {
        let wire = app.work_budget.begin("observer", &json!({})).unwrap();
        wire.status("completed");
    }
    app.observer
        .messages
        .push(Message::new_complete(Role::Assistant, raw.into()));
    finalize_observer_next_action_suggestion(app);
}

#[test]
fn same_task_decline_and_recovery_adjust_the_actual_system_line_without_spending_another_turn() {
    let (mut app, root) = crate::tui::events::tests::interaction_app();
    let path = root.path().join("budget.json");
    app.work_budget = WorkBudget::new("repair", 12, Some(path.clone()));
    let missing = response("read the required file", "tier: 2+1=3");
    let grounded = response(
        "tier: 2+1=3. Set tier=free for 3->3 vs 2->3. Compare active=true and active=false.",
        "read",
    );
    let base = perspective::Perspective::Standard.system("English");
    for (i, (cue, raw, next)) in [
        (Cue::Normal, &missing, Cue::Remind),
        (Cue::Remind, &missing, Cue::Refocus),
        (Cue::Refocus, &missing, Cue::Refocus),
        (Cue::Refocus, &grounded, Cue::Remind),
        (Cue::Remind, &grounded, Cue::Normal),
        (Cue::Normal, &grounded, Cue::Normal),
    ]
    .into_iter()
    .enumerate()
    {
        let system = start(&mut app);
        match cue {
            Cue::Normal => assert_eq!(system, base),
            Cue::Remind => assert!(
                system.contains("You are the observer")
                    && system.contains("Separate the human rule")
                    && !system.contains("Reset your review")
            ),
            Cue::Refocus => assert!(
                system.contains("Reset your review") && system.contains("valid counterexample")
            ),
        }
        reply(&mut app, raw);
        let work = WorkBudget::load("repair", path.clone()).unwrap();
        let state = work.snapshot();
        assert_eq!(state.requests.len(), i + 1);
        assert!(state.assists.is_empty());
        assert_eq!(state.task_requests(), i + 1);
        assert_eq!(state.observer_cue(), next);
        let actual = state.requests[i].observer_signal.unwrap();
        assert_eq!(actual.cue, cue);
        assert_eq!(
            actual.omitted_count,
            Some(if raw == &missing {
                Placement::SummaryOnly
            } else {
                Placement::Primary
            })
        );
        let hint = app.pending_observer_hint.as_deref().unwrap();
        assert_eq!(hint.contains("[Native contrasts"), raw == &missing);
        let env = app.pending_observer_advice.as_ref().unwrap();
        assert_eq!(
            env.suggestions[0].suggested_args,
            json!({"path":"tests/sample.rs"})
        );
        assert!(crate::tui::events::paired_observer_hint(env, Some(hint)));
        assert_eq!(
            app.observer
                .messages
                .iter()
                .rev()
                .find(|m| m.role == Role::Assistant)
                .unwrap()
                .raw_content
                .as_deref(),
            Some(raw.as_str())
        );
        app.work_budget = work;
    }
}

#[test]
fn changing_task_rejection_and_repair_do_not_poison_future_cues() {
    let (mut app, _root) = crate::tui::events::tests::interaction_app();
    let raw = response("read the file", "review");
    start(&mut app);
    app.work_budget = WorkBudget::new("other", 8, None);
    reply(&mut app, &raw);
    assert!(app.pending_observer_hint.is_none());
    assert!(app.work_budget.snapshot().requests[0]
        .observer_signal
        .is_none());
    start(&mut app);
    reply(&mut app, "{");
    assert!(app.pending_observer_hint.is_none());
    let request = app.observer_assist_request.as_mut().unwrap();
    request.repair_started = true;
    request.request_cursor = app.work_budget.snapshot().requests.len();
    reply(&mut app, &raw);
    let work = app.work_budget.snapshot();
    assert_eq!(work.observer_cue(), Cue::Normal);
    assert!(work.requests.iter().all(|r| r.observer_signal.is_none()));
    assert!(!app
        .pending_observer_hint
        .unwrap()
        .contains("[Native contrasts"));
}
