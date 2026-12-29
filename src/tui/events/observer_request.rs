//! Request-scoped Observer repair. Advice is never executable tool input.
use super::*;
use agent::context_compaction::role_memory::reread::RereadHandoff;
use std::hash::{Hash, Hasher};

mod delivery;
mod perspective;
#[cfg(test)]
mod signal_tests;
mod uncertain;
mod work_return;
pub(super) use delivery::take_delivery_window;
pub(super) mod reconnect;
pub(super) use work_return::{
    low_confidence_leaves_work, low_confidence_work_return, native_work_remains,
    rejected_repair_work_return, resume_rejected_test_review,
};

#[derive(Debug)]
pub(crate) struct ObserverAssistRequest {
    source_stamp: u64,
    pub(super) output: crate::observer_action::diagnostic::Output,
    perspective: perspective::Perspective,
    task_id: String,
    cue: crate::work_budget::Cue,
    review: Option<crate::observer_action::contrast::Review>,
    pub(super) signal: Option<crate::work_budget::ObserverSignal>,
    original_prompt: String,
    repair_used: bool,
    repair_started: bool,
    repairing_done: bool,
    pending_report_closeout: Option<super::report_closeout::Reason>,
    pub(super) return_for_delivery: Option<serde_json::Value>,
    request_cursor: usize,
    terminal_diagnosis: bool,
    pub(super) pending_repair: Option<String>,
    reconnect: reconnect::State,
}

impl ObserverAssistRequest {
    pub(super) fn new(app: &App, original_prompt: String) -> Self {
        let work = app.work_budget.snapshot();
        Self {
            source_stamp: source_stamp(app),
            original_prompt,
            output: Default::default(),
            perspective: Default::default(),
            repair_used: false,
            repair_started: false,
            repairing_done: false,
            pending_report_closeout: None,
            return_for_delivery: None,
            request_cursor: work.requests.len(),
            cue: work.observer_cue(),
            task_id: work.task_id,
            review: None,
            signal: None,
            terminal_diagnosis: false,
            pending_repair: None,
            reconnect: reconnect::State::default(),
        }
    }

    pub(super) fn for_reason(mut self, reason: &str) -> Self {
        self.terminal_diagnosis = reason == "blocked_terminal_diagnosis";
        self
    }

    pub(super) fn for_packet(
        mut self,
        packet: &serde_json::Value,
        output: crate::observer_action::diagnostic::Output,
        reason: &str,
    ) -> Self {
        self.output = output;
        self.perspective = perspective::Perspective::for_packet(packet, output, reason);
        self.review = crate::observer_action::contrast::Review::for_packet(packet, output, reason);
        if self.review.is_some() {
            self.perspective = self.perspective.with_cue(self.cue);
        }
        self.for_reason(reason)
    }

    fn schedule_repair(&mut self, raw: &str, issue: &str, handoff: Option<&RereadHandoff>) -> bool {
        if self.repair_used {
            return false;
        }
        self.repair_used = true;
        // Classify the requested repair even when the original done arguments are invalid.
        // Those arguments never become an executable suggestion or a report.
        self.repairing_done =
            suggestion::parse_observer_suggestion_envelope(raw).is_some_and(|env| {
                env.suggestions.first().is_some_and(|s| {
                    s.kind == suggestion::ObserverSuggestionKind::Done
                        && s.suggested_tool.as_deref() == Some("done")
                })
            });
        self.pending_repair = Some(crate::observer_action::repair_prompt(
            &self.original_prompt,
            raw,
            issue,
            handoff,
        ));
        true
    }
}

fn source_stamp(app: &App) -> u64 {
    let mut stamp = std::collections::hash_map::DefaultHasher::new();
    app.tool_root.hash(&mut stamp);
    // In-memory only: a queued request must never follow an edited route or
    // credential. Hash credentials; never serialize them into a receipt/prompt.
    for cfg in [&app.coder_cfg, &app.observer_cfg] {
        cfg.provider.key().hash(&mut stamp);
        cfg.model.hash(&mut stamp);
        cfg.base_url.hash(&mut stamp);
        cfg.api_key.hash(&mut stamp);
        cfg.max_tokens.hash(&mut stamp);
        cfg.temperature.to_bits().hash(&mut stamp);
        cfg.timeout_seconds.hash(&mut stamp);
    }
    app.observer_assist_max_tokens.hash(&mut stamp);
    app.lang.hash(&mut stamp);
    app.project_test_cmd.hash(&mut stamp);
    app.coder_intent_anchor
        .as_ref()
        .map(|a| a.revision)
        .hash(&mut stamp);
    if let Some(session) = &app.coder_session {
        serde_json::to_string(&session.messages)
            .unwrap_or_default()
            .hash(&mut stamp);
    }
    for message in &app.coder.messages {
        std::mem::discriminant(&message.role).hash(&mut stamp);
        message.content.hash(&mut stamp);
        message.complete.hash(&mut stamp);
    }
    stamp.finish()
}

fn request_is_current(app: &App) -> bool {
    app.observer_assist_request.as_ref().is_none_or(|request| {
        request.source_stamp == source_stamp(app) && app.work_budget.is_task(&request.task_id)
    })
}

/// Coder advancement invalidates in-flight advice, even on a continuation. Only
/// already completed advice for the same intent may be consumed by that turn.
pub(super) fn prepare_coder_continuation(app: &mut App, anchor: &intent::IntentAnchor) {
    if !anchor.last_update_no_op || !request_is_current(app) {
        app.pending_observer_hint = None;
        app.pending_observer_advice = None;
    }
    if app.observer_next_action_mode {
        if let Some(task) = app.observer_task.take() {
            task.abort();
        }
        app.observer.finish_stream();
        app.observer_next_action_mode = false;
        app.observer_generation = app.observer_generation.wrapping_add(1);
        app.ignore_observer_tokens = true;
    }
    app.observer_assist_request = None;
}

pub(super) fn discard_pending_assist(app: &mut App) {
    app.observer_assist_request = None;
    app.pending_observer_hint = None;
    app.pending_observer_advice = None;
}

pub(super) async fn maybe_observer_action_repair(app: &mut App, tx: &mpsc::Sender<RequestEvent>) {
    if app.observer.streaming || app.coder.streaming {
        return;
    }
    if !request_is_current(app) {
        discard_pending_assist(app);
        return;
    }
    let Some(prompt) = app
        .observer_assist_request
        .as_mut()
        .and_then(|r| r.pending_repair.take())
    else {
        return;
    };
    if app.work_budget.remaining_for("observer") == 0 {
        app.observer.push_tool("(next-action) repair not started: task allowance exhausted; the incomplete outcome and raw response are retained.".into());
        return;
    }
    if let Some(problem) = validate_pane_ready(app, PaneId::Observer) {
        app.observer.push_tool(problem);
        app.observer_assist_request = None;
        return;
    }
    if let Some(request) = &mut app.observer_assist_request {
        request.repair_started = true;
    }
    let budget = app.work_budget.clone();
    start_request(
        app,
        tx,
        prompt,
        "[NEXT-ACTION REPAIR] attempt=1/1".to_string(),
        budget,
    )
    .await;
}

/// A semantic range rejection cannot become an executable read. Avoid buying
/// another Observer response when its task charge displaces a needed Coder turn.
pub(super) fn finalize_observer_next_action_suggestion(app: &mut App) {
    if !request_is_current(app) {
        discard_pending_assist(app);
        app.last_observer_suggestion = None;
        app.observer.push_tool(
            "(next-action) Coder context changed; stale advice was not forwarded.".to_string(),
        );
        return;
    }
    // The current streaming slot is authoritative, including an empty response.
    // Never fall back to an older successful Observer answer.
    let Some(idx) = app
        .observer
        .messages
        .iter()
        .rposition(|m| matches!(m.role, Role::Assistant) && m.complete)
    else {
        return;
    };
    let raw = app.observer.messages[idx].content.clone();
    let coder_remaining = app.work_budget.remaining_for("coder");
    let crate::observer_action::ResolvedAdvice {
        patch_preview,
        mut hint,
        envelope: parsed,
        issue,
        reread_handoff,
        test_recipe_retained,
    } = crate::observer_action::resolve_advice(
        &raw,
        app.coder_session
            .as_ref()
            .map(|s| s.messages.as_slice())
            .unwrap_or(&[]),
        app.project_test_cmd.as_deref(),
        super::observer_assist::execution_root(app).as_deref(),
        Some(coder_remaining),
    );
    app.pending_observer_hint = None;
    app.pending_observer_advice = None;
    if let Some(recovery) = suggestion::framing_recovery(&raw) {
        app.observer.push_tool(format!("(next-action) JSON envelope framing recovered: {recovery:?}; authored values and raw response retained; normal action and evidence gates apply."));
    }
    if let Some(issue) = issue {
        if suggestion::transport_issue_for_raw(&raw).is_some() {
            if let Some(request) = &app.observer_assist_request {
                if let Err(error) = app.work_budget.reject_transport(
                    "observer",
                    request.request_cursor,
                    crate::work_budget::TransportRejection::ObserverEnvelope,
                ) {
                    app.observer
                        .push_tool(format!("Transport accounting failed: {error}"));
                    app.observer_assist_request = None;
                    return;
                }
            }
        }
        // Keep the failed answer intact for inspection; neither free text nor
        // quickest_check can supply missing tool identity or arguments.
        app.observer.push_tool(format!("(next-action) invalid response prevented automatic forwarding: {issue}; raw Observer output was preserved."));
        if let Some(window) = delivery::return_for_overlong_read(parsed.as_ref(), app) {
            app.observer_assist_request
                .as_mut()
                .unwrap()
                .return_for_delivery = Some(window);
            app.observer.push_tool("Oversized read rejected. The native validator identified a bounded window on an outstanding target for the next Coder turn.".into());
            return;
        }
        let scheduled = app
            .observer_assist_request
            .as_mut()
            .is_some_and(|r| r.schedule_repair(&raw, &issue, reread_handoff.as_ref()));
        app.observer.push_tool(
            if scheduled {
                "(next-action) requesting one explicit action-contract repair."
            } else {
                "(next-action) no further repair; retained for review."
            }
            .to_string(),
        );
        if !scheduled {
            if let Some(handoff) = &reread_handoff {
                app.observer.push_tool(handoff.guidance());
            }
        }
        let fallback = app.observer_assist_request.as_ref().and_then(|r| {
            use super::report_closeout::Reason;
            if scheduled || !r.repair_started || r.terminal_diagnosis {
                return None;
            }
            let work = app.work_budget.snapshot();
            let [wire] = work.requests.get(r.request_cursor..)? else {
                return None;
            };
            if wire.role != "observer" {
                return None;
            }
            let malformed = wire.status == "completed"
                && wire.transport_rejection
                    == Some(crate::work_budget::TransportRejection::ObserverEnvelope);
            // The one repair was rejected as well: malformed, semantically invalid
            // (a parsed action the native gates refused), or a truncated `done`.
            // When every native obligation is already current, only the authored
            // report remains. Current native proof, not rejected prose, admits
            // the report-only fallback.
            let answered =
                wire.status == "completed" || (r.repairing_done && wire.status == "output_limited");
            if answered && super::report_closeout::ready(app, Reason::Verified) {
                return Some(Reason::Verified);
            }
            (malformed && super::report_closeout::ready(app, Reason::LastCoderRequest))
                .then_some(Reason::LastCoderRequest)
        });
        if let Some(reason) = fallback {
            app.observer_assist_request
                .as_mut()
                .unwrap()
                .pending_report_closeout = Some(reason);
            app.observer.push_tool("(next-action) repair rejected. Returning one report-only request to the Coder within its own allowance. The Coder must account for every unfinished criterion.".into());
        }
    } else if let Some(parsed) = parsed.as_ref() {
        if let Some(request) = app
            .observer_assist_request
            .as_mut()
            .filter(|r| !r.repair_started)
        {
            request.signal = request
                .review
                .as_ref()
                .and_then(|review| review.assess(&raw, request.cue, patch_preview, hint.as_mut()));
            if let Some(signal) = request.signal {
                if let Err(error) = app.work_budget.record_observer_signal(
                    &request.task_id,
                    request.request_cursor,
                    signal,
                ) {
                    app.observer
                        .push_tool(format!("Observer comparison could not be saved: {error}"));
                }
            }
        }
        app.observer.messages[idx].raw_content = Some(raw);
        app.observer.messages[idx].content =
            suggestion::format_observer_suggestion_envelope(parsed);
        if test_recipe_retained {
            app.observer.push_tool("(next-action) The test proposal lacked a usable edit. Its explanation was retained as advice without a tool call.".into());
        }
        let terminal = app
            .observer_assist_request
            .as_ref()
            .is_some_and(|req| req.terminal_diagnosis);
        if (coder_remaining == 0 || terminal) && !app.coder.streaming {
            let path = coder_session::session_path(app);
            let task_id = app.work_budget.snapshot().task_id;
            if let Some(session) = &mut app.coder_session {
                if let Err(error) =
                    agent::iteration_handoff::remember(session, path.as_deref(), &task_id, parsed)
                {
                    app.observer.push_tool(format!(
                        "Could not save the next iteration's Observer note: {error}"
                    ));
                }
            }
        }
        if let Some(hint) = hint.filter(|_| {
            !app.observer_assist_request
                .as_ref()
                .is_some_and(|r| r.terminal_diagnosis)
        }) {
            app.pending_observer_hint = Some(hint);
            app.pending_observer_advice = Some(parsed.clone());
            app.coder.push_tool("(observer suggestion) queued an advisory next step for the next coder continuation.".to_string());
        }
        uncertain::queue_report(app, parsed);
    }
    app.last_observer_suggestion = parsed;
    let stamp = source_stamp(app);
    if let Some(request) = app.observer_assist_request.as_mut() {
        request.source_stamp = stamp;
    }
}

pub(super) async fn maybe_report_closeout(app: &mut App, tx: &mpsc::Sender<RequestEvent>) -> bool {
    if app.coder.streaming || app.observer.streaming || !request_is_current(app) {
        return false;
    }
    let Some(reason) = app
        .observer_assist_request
        .as_mut()
        .and_then(|r| r.pending_report_closeout.take())
    else {
        return false;
    };
    if !super::report_closeout::ready(app, reason) {
        return false;
    }
    let prompt = match reason {
        super::report_closeout::Reason::LowConfidence => "The Observer primary action is below the existing confidence threshold and was not adopted. Use one report-only request to author done from native evidence and exact acceptance references. If anything is unfinished, give a blocked report with every outstanding criterion and a concrete next action for the next predeclared iteration. Do not infer progress or execute any Observer suggestion. All completion and approval gates still apply.",
        _ => "The Observer repair was rejected. Use one report-only request to author done from the retained native evidence and exact acceptance references. If anything remains unverified, give a blocked report with the outstanding criteria and a concrete next action. All completion gates still apply.",
    };
    send_coder_input(app, tx, prompt.into(), CoderInput::ReportCloseout).await;
    app.report_closeout_attempted
}

pub(super) async fn send_next_action_assist(
    app: &mut App,
    tx: &mpsc::Sender<RequestEvent>,
    selector: &str,
    reason_hint: &str,
) {
    if let Some(problem) = validate_pane_ready(app, PaneId::Observer) {
        app.observer.push_tool(problem);
        return;
    }

    app.right_tab = RightTab::Observer;
    app.observer.scroll = 0;
    let packet = match build_tui_meta_failure_packet_for_selector(app, selector) {
        Ok(packet) => packet,
        Err(msg) => {
            app.observer.push_tool(msg);
            return;
        }
    };
    let target_id = packet
        .get("target_message_id")
        .and_then(|v| v.as_str())
        .unwrap_or("coder");
    let failure_kind = packet
        .get("failure_kind")
        .and_then(|v| v.as_str())
        .unwrap_or("unclear");
    let (mut prompt, output) =
        super::observer_assist::next_action_request(&packet, app.lang.as_str(), reason_hint);
    if reason_hint == "blocked_terminal_diagnosis" {
        prompt.push_str("\n[Blocked terminal diagnosis] This episode is stopping incomplete. Diagnose why the Coder is blocked using native evidence, identify the exact missing fact or next action, and preserve every pending obligation. Return a no-tool clarify suggestion with empty suggested_args. Do not claim completion, request execution, or raise confidence to obtain forwarding. This is one diagnostic round trip, not another work loop.");
    }
    let label = format!("[NEXT-ACTION] target={target_id} kind={failure_kind}");

    if let Some(handle) = app.observer_task.take() {
        handle.abort();
    }

    let request =
        ObserverAssistRequest::new(app, prompt.clone()).for_packet(&packet, output, reason_hint);
    app.observer_assist_request = Some(request);
    let budget = app.work_budget.clone();
    start_request(app, tx, prompt, label, budget).await;
}

async fn start_request(
    app: &mut App,
    tx: &mpsc::Sender<RequestEvent>,
    prompt: String,
    label: String,
    budget: crate::work_budget::WorkBudget,
) {
    if let Some(request) = app.observer_assist_request.as_mut() {
        request.request_cursor = app.work_budget.snapshot().requests.len();
        request.reconnect.started(&prompt);
    }
    app.observer_meta_mode = false;
    app.observer_next_action_mode = true;
    app.last_observer_suggestion = None;
    app.pending_observer_hint = None;
    app.pending_observer_advice = None;
    app.ignore_observer_tokens = false;
    app.observer_loop_retry_budget = 0;
    app.observer_loop_pending = None;
    app.observer_lang_retry_budget = 1;
    app.observer_lang_pending = None;
    app.observer.push_user(label);
    app.observer.streaming = true;
    app.observer
        .messages
        .push(Message::new_streaming(Role::Assistant));

    let (output, perspective) = app
        .observer_assist_request
        .as_ref()
        .map(|r| (r.output, r.perspective))
        .unwrap_or_default();
    let cfg = next_action_config(&app.observer_cfg, app.observer_assist_max_tokens);
    let lang = app.lang.clone();
    let handle = request_stream::spawn(
        tx,
        &mut app.observer_generation,
        Some(crate::work_budget::Context {
            budget,
            role: "observer",
        }),
        move |tx| async move {
            use crate::config::ProviderKind;
            use crate::streaming::{stream_anthropic, stream_observer_action};
            let client = reqwest::Client::new();
            let system = perspective.system(language_instruction(Some(&lang), &cfg.mode));
            let messages = vec![
                ChatMessage {
                    role: "system".to_string(),
                    content: system,
                },
                ChatMessage {
                    role: "user".to_string(),
                    content: prompt,
                },
            ];
            let result = match cfg.provider {
                ProviderKind::Anthropic => {
                    stream_anthropic(&client, &cfg, &messages, tx.clone()).await
                }
                ProviderKind::Hf => {
                    let provider = providers::build_provider(client.clone(), &cfg);
                    let req = ChatRequest {
                        messages: messages.clone(),
                        temperature: Some(0.2),
                        max_tokens: Some(cfg.max_tokens),
                        metadata: None,
                    };
                    match provider.chat(&req).await {
                        Ok(resp) => {
                            fake_stream_text(&tx, &resp.content).await;
                            Ok(())
                        }
                        Err(e) => Err(e),
                    }
                }
                _ => stream_observer_action(&client, &cfg, &messages, output, tx.clone()).await,
            };
            if let Err(e) = result {
                let prefix = match lang.as_str() {
                    "fr" => "Observer next-action failed",
                    "en" => "Observer next-action failed",
                    _ => "Observer next-action failed",
                };
                let _ = tx.send(StreamToken::Error(format!("{prefix}: {e}"))).await;
            }
            None
        },
    );
    app.observer_task = Some(handle);
}

/// The effective next-action settings are also used by coupled run receipts.
pub(super) fn next_action_config(
    cfg: &crate::config::RunConfig,
    max_tokens: Option<u32>,
) -> crate::config::RunConfig {
    let mut cfg = cfg.clone();
    cfg.temperature = 0.2;
    cfg.max_tokens = max_tokens.unwrap_or_else(|| cfg.max_tokens.min(1200));
    cfg
}
