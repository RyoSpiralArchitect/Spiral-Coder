use super::*;
use serde_json::json;

pub(crate) fn example() -> Value {
    json!({
        "work_budget":{"next_coder_turn":"work"},
        "execution_evidence":{"actions":[{
            "tool":"exec","arguments":{"command":"cargo test"},"executed":true,
            "succeeded":false,"freshness":"current","call_id":"f"
        }]},
        "task_obligations":{
            "required_diagnostic_read":{"path":"tests/sample.rs","failed_check":"cargo test"},
            "authored_test_failure":{"check":"cargo test","sites":[
                {"line":21,"assertion":{"check_call_id":"f","left":"Number(3)","right":"2",
                    "input_omissions":{"field":"tier","explicit_at":{"free":[7,9]},"absent_at":[8],
                    "if_default":{"value":"free","matches_operand":"left","explicit_plus_absent":"2 + 1 = 3"}}}},
                {"line":40,"assertion":{"check_call_id":"f","left":"Number(2)","right":"1",
                    "repeated_input":{"field":"active","value":true,"row_lines":[28,29],"held_fields":["key"]}}}
            ]}
        }
    })
}

pub(crate) fn response(why: &str, summary: &str) -> String {
    json!({"summary":summary,"response_contract":{"required":true,"focus_axes":[],"note":""},
        "suggestions":[{"kind":"read","reason":why,"confidence":0.95,"suggested_tool":"read_file",
            "suggested_args":{"path":"tests/sample.rs"},"based_on":["authored_test_failure"]}]
    })
    .to_string()
}

fn review(packet: &Value) -> Option<Review> {
    Review::for_packet(packet, Output::Diagnostic, "verification_failure")
}

#[test]
fn a_low_confidence_reply_can_inform_the_next_cue_without_reaching_the_coder() {
    let study = review(&example()).unwrap();
    let mut raw: Value = serde_json::from_str(&response("Inspect the test", "Read")).unwrap();
    raw["suggestions"][0]["confidence"] = json!(0.74);
    let text = raw.to_string();
    let env = suggestion::parse_observer_suggestion_envelope(&text).unwrap();
    assert!(crate::tui::events::build_observer_suggestion_soft_hint(&env).is_none());
    assert!(crate::tui::events::build_observer_response_contract(&env).is_none());
    let signal = study.assess(&text, Cue::Normal, None, None).unwrap();
    assert!(!signal.supplemented);
    assert_eq!(signal.next_cue(), Cue::Remind);
}

#[test]
fn raw_reason_summary_and_runtime_fallback_have_separate_attribution() {
    let study = review(&example()).unwrap();
    let prompt = study.prompt();
    assert!(
        prompt.contains("L21 tier") && prompt.contains("L28/29") && prompt.contains("untested")
    );
    let run = |why: &str, summary: &str| {
        let mut hint = "original".to_owned();
        let observed = study
            .assess(&response(why, summary), Cue::Remind, None, Some(&mut hint))
            .unwrap();
        (observed, hint)
    };
    let (a, h) = run(
        "I am the Observer. I accept. free_count 3 vs 2.",
        "tier 2+1=3. active=true vs active=false",
    );
    assert_eq!(
        a,
        ObserverSignal {
            cue: Cue::Remind,
            count_operands: Some(Placement::Primary),
            omitted_count: Some(Placement::SummaryOnly),
            omission_control: Some(Placement::Missing),
            repeated_flag: Some(Placement::SummaryOnly),
            supplemented: true,
            ..Default::default()
        }
    );
    assert_eq!(a.next_cue(), Cue::Remind);
    assert!(
        h.starts_with("original\n[Native contrasts, untested]")
            && h.contains("tier")
            && h.contains("active=false")
    );
    let (b, h) = run(
        "tier が省略されたら 2 + 1 = 3。",
        "Keep current obligations.",
    );
    assert_eq!(b.omitted_count, Some(Placement::Primary));
    assert_eq!(b.repeated_flag, Some(Placement::Missing));
    assert_eq!(b.next_cue(), Cue::Remind);
    assert!(h.contains("tier=free") && h.contains("active=true"));
    let (c, h) = run(
        "tier=free 3→3 vs 2→3, active:true vs active:false.",
        "review",
    );
    assert!(!c.supplemented);
    assert_eq!(h, "original");
    assert_eq!(c.repeated_flag, Some(Placement::Primary));
    assert_eq!(c.omission_control, Some(Placement::Primary));
    assert_eq!(c.next_cue(), Cue::Normal);
    let unqueued = study
        .assess(&response("read", "only"), Cue::Normal, None, None)
        .unwrap();
    assert!(!unqueued.supplemented);
}

#[test]
fn counts_in_prose_or_a_sum_are_partial_while_a_bound_control_can_release_the_cue() {
    let mut study = review(&example()).unwrap();
    study.toggle = None;
    let audit = |reason, summary, cue, preview| {
        study
            .assess(&response(reason, summary), cue, preview, None)
            .unwrap()
    };
    let test = "Set tier: free. Default 3 -> 3 vs explicit 2 -> 3.";
    let prose = "The omitted tier counts as free, giving 3 rather than 2.";
    let partial = audit(prose, test, Cue::Remind, None);
    assert_eq!(partial.count_operands, Some(Placement::Primary));
    assert_eq!(partial.omitted_count, Some(Placement::Missing));
    assert_eq!(partial.omission_control, Some(Placement::SummaryOnly));
    for cue in [Cue::Normal, Cue::Remind, Cue::Refocus] {
        for text in [prose, "tier 2+1=3"] {
            assert_eq!(audit(text, "", cue, None).next_cue(), Cue::Remind);
            assert_eq!(
                audit(text, "", cue, Some(PatchPreview::Changes)).next_cue(),
                Cue::Remind
            );
        }
    }
    assert_eq!(
        audit("observe", test, Cue::Remind, None).next_cue(),
        Cue::Refocus
    );
    assert_eq!(audit(test, "", Cue::Remind, None).next_cue(), Cue::Normal);
    for p in [PatchPreview::Unchanged, PatchPreview::Mismatch] {
        assert_eq!(
            audit(test, "", Cue::Remind, Some(p)).next_cue(),
            Cue::Refocus
        );
    }
    for why in [
        "tier=free 2->3",
        "tier=free 2->3 and 3->2",
        "tier=paid 2->3 3->3",
        "tier=free 12->3 3->3",
        "tier=free 2->3 3->3.5",
        "other_tier=free 2->3 3->3",
        "tier=free 3->3 -2->3",
    ] {
        assert_eq!(
            audit(why, "", Cue::Remind, None).omission_control,
            Some(Placement::Missing),
            "{why}"
        );
    }
}

#[test]
fn near_misses_and_missing_observations_do_not_manufacture_recovery() {
    let study = review(&example()).unwrap();
    for why in [
        "tier 12+1=3",
        "tier -2+1=3",
        "tier 2+1=30",
        "tier 2+1=3.14",
        "tier 2+1=4",
        "other_tier 2+1=3",
        "active=true, inactive=false",
        "active=true, active=falsey",
        "true and false",
        "次は2+1=3",
    ] {
        let sample = study
            .assess(&response(why, "uncertain"), Cue::Normal, None, None)
            .unwrap();
        assert_eq!(sample.next_cue(), Cue::Remind, "{why}");
    }
    let raw=json!({"summary":"review","suggestions":[{"kind":"clarify","reason":"uncertain","confidence":0.8,"suggested_tool":null,"suggested_args":{},"based_on":[]}]}).to_string();
    for s in [&raw[..], "bad", "{}"] {
        assert!(study.assess(s, Cue::Remind, None, None).is_none());
    }
}

#[test]
fn current_work_and_unambiguous_native_receipt_are_required() {
    for (field, val) in [
        ("freshness", json!("superseded")),
        ("executed", json!(false)),
        ("succeeded", json!(true)),
        ("call_id", json!("unrelated")),
        ("tool", json!("read_file")),
        ("arguments", json!({"command":"other"})),
    ] {
        let mut p = example();
        p["execution_evidence"]["actions"][0][field] = val;
        assert!(review(&p).is_none(), "{field}");
    }
    let mut p = example();
    let a = p["execution_evidence"]["actions"][0].clone();
    p["execution_evidence"]["actions"]
        .as_array_mut()
        .unwrap()
        .push(a);
    assert!(review(&p).is_none());
    for (output, reason) in [
        (Output::General, "blocked_terminal_diagnosis"),
        (Output::TestReview, "authored_test_review"),
        (Output::General, "authored_test_review"),
    ] {
        assert!(Review::for_packet(&example(), output, reason).is_none());
    }
    for turn in ["exhausted", "report_only"] {
        let mut p = example();
        p["work_budget"]["next_coder_turn"] = json!(turn);
        assert!(review(&p).is_none());
    }
    for (field, val) in [
        ("report_repair", json!({})),
        ("required_recheck", json!("cargo test")),
    ] {
        let mut p = example();
        p["task_obligations"][field] = val;
        assert!(review(&p).is_none());
    }
}

#[test]
fn a_bound_output_pair_requires_the_measured_direction_and_correct_field() {
    let mut p = json!({"work_budget":{"next_coder_turn":"work"},
    "role_history":{"receipts":{"tool_observation":{
        "comparison_call_id":"compare","later_recorded_edit":false,
        "output_comparison":{"call_id":"compare","fields":{"size":{"observed":-3,"target":null}}}
    }}}});
    let r = Review::for_packet(&p, Output::General, "recovery").unwrap();
    for (why, v) in [
        ("size: -3 -> null", Placement::Primary),
        ("size: null -> -3", Placement::Missing),
        ("other_size: -3 -> null", Placement::Missing),
    ] {
        let signal = r
            .assess(&response(why, "review"), Cue::Normal, None, None)
            .unwrap();
        assert_eq!(signal.output_pair, Some(v));
    }
    for (k, v) in [
        ("later_recorded_edit", json!(true)),
        ("comparison_call_id", json!("stale")),
    ] {
        let old = p["role_history"]["receipts"]["tool_observation"][k].take();
        p["role_history"]["receipts"]["tool_observation"][k] = v;
        assert!(Review::for_packet(&p, Output::General, "recovery").is_none());
        p["role_history"]["receipts"]["tool_observation"][k] = old;
    }
}
