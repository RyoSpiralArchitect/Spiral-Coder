use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::config::{PartialConfig, RunConfig};
use crate::modes::Mode;
use crate::tui::app::{App, Message, Role};
use crate::tui::{events, intent};

pub(crate) mod catalog;
pub(crate) mod diagnostics;
mod preflight;
pub(crate) use preflight::{case_append_preflight, is_replay_spec};

pub(crate) fn select_cases(
    spec: &TuiReplaySpec,
    filter: Option<&str>,
    max_cases: Option<usize>,
) -> Vec<TuiReplayCase> {
    let filter_lc = filter.map(str::to_ascii_lowercase);
    let mut selected: Vec<TuiReplayCase> = spec
        .cases
        .iter()
        .filter(|case| {
            filter_lc.as_deref().is_none_or(|needle| {
                case.id.to_ascii_lowercase().contains(needle)
                    || case
                        .tags
                        .iter()
                        .any(|tag| tag.to_ascii_lowercase().contains(needle))
            })
        })
        .cloned()
        .collect();
    if let Some(limit) = max_cases.map(|n| n.max(1)) {
        selected.truncate(limit);
    }
    selected
}

fn default_spec_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplaySpec {
    #[serde(default = "default_spec_version")]
    pub version: u32,
    #[serde(default)]
    pub defaults: TuiReplayDefaults,
    #[serde(default)]
    pub cases: Vec<TuiReplayCase>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TuiReplayDefaults {
    #[serde(default)]
    pub tool_root: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplayCase {
    pub id: String,
    pub prompt: String,
    #[serde(default)]
    pub tool_root: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub reason_hint: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub coder_messages: Vec<TuiReplayMessage>,
    /// Raw OpenAI-style messages for a resumed `coder_session`. Projected
    /// obligations and execution evidence come from this transcript, not from
    /// `coder_messages` (which drives the visible panes and target selection).
    #[serde(default)]
    pub session_messages: Vec<Value>,
    /// Seed a bounded task budget before the packet is built. Spent requests
    /// are recorded as completed task-charged receipts for the given role.
    #[serde(default)]
    pub work_budget: Option<TuiReplayBudget>,
    /// Index into `session_messages` where the current coupled chain round
    /// begins. Calls and current checks before it are the round's baseline for
    /// the blocked-report return; without it, the case is not a chain round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain_round_start: Option<usize>,
    pub observer_response: Value,
    #[serde(default)]
    pub checks: Vec<TuiReplayCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplayBudget {
    pub request_limit: usize,
    #[serde(default)]
    pub observer_reserved_requests: usize,
    #[serde(default)]
    pub spent_coder_requests: usize,
    #[serde(default)]
    pub spent_observer_requests: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplayMessage {
    pub role: TuiReplayMessageRole,
    pub content: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TuiReplayMessageRole {
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TuiReplayCheck {
    SuggestionParsed,
    SuggestionNotParsed,
    HintQueued,
    HintNotQueued,
    ContractQueued,
    ObserverContains {
        value: String,
    },
    CoderSystemContains {
        value: String,
    },
    TargetMessageContains {
        value: String,
    },
    ObserverPromptContains {
        value: String,
    },
    ObserverToolContains {
        value: String,
    },
    /// The headless coupled driver would return work to the Coder next, with a
    /// runtime continuation containing `value`.
    CoderWorkReturned {
        value: String,
    },
    CoderWorkNotReturned,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplayArtifacts {
    pub case_dir: PathBuf,
    pub packet_path: PathBuf,
    pub observer_prompt_path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observer_repair_prompt_path: Option<PathBuf>,
    pub observer_response_path: PathBuf,
    pub preview_messages_path: PathBuf,
    pub case_report_path: PathBuf,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TuiReplayMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) observer_signal: Option<crate::work_budget::ObserverSignal>,
    pub suggestion_parsed: bool,
    pub hint_queued: bool,
    pub contract_queued: bool,
    pub observer_message_count: usize,
    pub coder_preview_system_count: usize,
    pub target_message_id: Option<String>,
    pub failure_kind: String,
    #[serde(default)]
    pub coder_work_returned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplayCheckResult {
    pub label: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplayCaseReport {
    pub id: String,
    pub ok: bool,
    pub prompt: String,
    pub tags: Vec<String>,
    pub root: String,
    pub lang: String,
    pub artifacts: TuiReplayArtifacts,
    pub metrics: TuiReplayMetrics,
    pub checks: Vec<TuiReplayCheckResult>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TuiReplaySummary {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub passed_ids: Vec<String>,
    pub failed_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiReplayReport {
    pub version: u32,
    pub spec_path: PathBuf,
    pub out_dir: PathBuf,
    pub summary: TuiReplaySummary,
    pub cases: Vec<TuiReplayCaseReport>,
}

pub async fn run(args: crate::TuiReplayArgs, common: crate::CommonArgs) -> Result<()> {
    let cwd = std::env::current_dir().context("failed to get current directory")?;
    let base_root = args
        .tool_root
        .clone()
        .or_else(|| cwd.to_str().map(|s| s.to_string()))
        .unwrap_or_else(|| ".".to_string());
    let base_root_path = PathBuf::from(&base_root);
    let spec_path = resolve_path(&base_root_path, args.spec);
    let spec = load_spec(&spec_path)?;

    let out_dir = match args.out_dir {
        Some(explicit) => explicit,
        None => crate::runtime_storage::child_replay_dir(&base_root_path)?.unwrap_or_else(|| {
            base_root_path.join(format!(
                ".tmp/tui_replay_{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            ))
        }),
    };
    std::fs::create_dir_all(&out_dir)
        .with_context(|| format!("failed to create tui replay out dir: {}", out_dir.display()))?;

    let selected = select_cases(&spec, args.filter.as_deref(), args.max_cases);
    if selected.is_empty() {
        return Err(diagnostics::empty_selection(
            &spec_path,
            &base_root_path,
            args.filter.as_deref(),
            &spec.cases,
        ));
    }

    eprintln!(
        "[tui-replay] spec={} cases={} out={}",
        spec_path.display(),
        selected.len(),
        out_dir.display()
    );

    let mut reports = Vec::new();
    for (idx, case) in selected.iter().enumerate() {
        eprintln!(
            "[tui-replay] case {}/{}: {}",
            idx + 1,
            selected.len(),
            case.id
        );
        let report = run_case(
            idx,
            &common,
            &spec.defaults,
            case,
            &spec_path,
            &base_root_path,
            &out_dir,
        )?;
        eprintln!(
            "[tui-replay] {} {}",
            if report.ok { "PASS" } else { "FAIL" },
            report.id
        );
        reports.push(report);
    }

    let report = build_report(spec_path.clone(), out_dir.clone(), reports);
    let report_path = out_dir.join("report.json");
    save_report(&report_path, &report)?;
    eprintln!(
        "[tui-replay] summary: {}/{} passed, report={}",
        report.summary.passed,
        report.summary.total,
        report_path.display()
    );
    if report.summary.failed > 0 {
        anyhow::bail!(diagnostics::failed_report(&report));
    }
    Ok(())
}

fn run_case(
    idx: usize,
    common: &crate::CommonArgs,
    defaults: &TuiReplayDefaults,
    case: &TuiReplayCase,
    spec_path: &Path,
    base_root_path: &Path,
    out_dir: &Path,
) -> Result<TuiReplayCaseReport> {
    let input_error = |error| diagnostics::case_input_error(spec_path, base_root_path, case, error);
    validate_case(case).map_err(input_error)?;
    let root = resolve_case_root(base_root_path, defaults, case);
    let lang = case
        .lang
        .clone()
        .or_else(|| defaults.lang.clone())
        .unwrap_or_else(|| "en".to_string());
    let mut app = build_app(common, &root, &lang)?;
    app.coder_intent_anchor = Some(intent::apply_intent_update(
        None,
        intent::normalize_intent_update(&case.prompt, None),
        &case.prompt,
    ));
    app.coder.messages = case_messages(case);
    if !case.session_messages.is_empty() {
        app.coder_session = Some(crate::agent_session::AgentSession::new(
            Some(root.clone()),
            None,
            Some(root.clone()),
            None,
            case.session_messages.clone(),
        ));
    }
    if let Some(budget) = &case.work_budget {
        app.work_budget =
            crate::work_budget::WorkBudget::new(case.prompt.trim_end(), budget.request_limit, None);
        app.work_budget
            .configure(crate::work_budget::BudgetPolicy {
                observer_reserved_requests: budget.observer_reserved_requests,
                ..Default::default()
            })
            .map_err(|e| input_error(anyhow::anyhow!(e)))?;
        for (role, count) in [
            ("coder", budget.spent_coder_requests),
            ("observer", budget.spent_observer_requests),
        ] {
            for _ in 0..count {
                let request = app
                    .work_budget
                    .begin(role, &serde_json::json!({}))
                    .map_err(|e| input_error(anyhow::anyhow!(e)))?;
                request.status("completed");
                drop(request);
            }
        }
    }

    let (selector, reason_hint) =
        resolve_selector_and_reason(&app.coder.messages, case).map_err(input_error)?;
    let observer_response_raw =
        render_observer_response(&case.observer_response).map_err(input_error)?;
    let outcome = events::replay_observer_next_action_round(
        &mut app,
        &selector,
        &reason_hint,
        &observer_response_raw,
        case.chain_round_start,
    )
    .map_err(|e| input_error(anyhow::anyhow!(e)))?;

    let case_dir = out_dir.join(format!("{:03}-{}", idx + 1, sanitize_case_id(&case.id)));
    std::fs::create_dir_all(&case_dir)
        .with_context(|| format!("failed to create case dir: {}", case_dir.display()))?;

    let packet_path = case_dir.join("packet.json");
    let observer_prompt_path = case_dir.join("observer_prompt.txt");
    let observer_response_path = case_dir.join("observer_response.txt");
    let preview_messages_path = case_dir.join("coder_preview_messages.json");
    let case_report_path = case_dir.join("case_report.json");

    std::fs::write(&packet_path, serde_json::to_string_pretty(&outcome.packet)?)
        .with_context(|| format!("failed to write {}", packet_path.display()))?;
    std::fs::write(&observer_prompt_path, outcome.observer_prompt.as_bytes())
        .with_context(|| format!("failed to write {}", observer_prompt_path.display()))?;
    let observer_repair_prompt_path = if let Some(prompt) = outcome.observer_repair_prompt.as_ref()
    {
        let path = case_dir.join("observer_repair_prompt.txt");
        std::fs::write(&path, prompt)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Some(path)
    } else {
        None
    };
    std::fs::write(
        &observer_response_path,
        outcome.observer_raw_response.as_bytes(),
    )
    .with_context(|| format!("failed to write {}", observer_response_path.display()))?;
    std::fs::write(
        &preview_messages_path,
        serde_json::to_string_pretty(&outcome.coder_preview_messages)?,
    )
    .with_context(|| format!("failed to write {}", preview_messages_path.display()))?;

    let metrics = TuiReplayMetrics {
        observer_signal: outcome.observer_signal,
        suggestion_parsed: outcome.parsed_suggestion.is_some(),
        hint_queued: outcome.pending_observer_hint.is_some(),
        contract_queued: outcome.pending_observer_contract.is_some(),
        observer_message_count: app.observer.messages.len(),
        coder_preview_system_count: outcome
            .coder_preview_messages
            .iter()
            .filter(|m| m.role == "system")
            .count(),
        target_message_id: outcome.target_message_id.clone(),
        failure_kind: outcome.failure_kind.clone(),
        coder_work_returned: outcome.coder_work_return.is_some(),
    };
    let checks = evaluate_checks(case, &outcome, &metrics);
    let ok = checks.iter().all(|c| c.ok);

    let report = TuiReplayCaseReport {
        id: case.id.clone(),
        ok,
        prompt: case.prompt.clone(),
        tags: case.tags.clone(),
        root,
        lang,
        artifacts: TuiReplayArtifacts {
            case_dir: case_dir.clone(),
            packet_path,
            observer_prompt_path,
            observer_repair_prompt_path,
            observer_response_path,
            preview_messages_path,
            case_report_path: case_report_path.clone(),
        },
        metrics,
        checks,
    };
    std::fs::write(&case_report_path, serde_json::to_string_pretty(&report)?)
        .with_context(|| format!("failed to write {}", case_report_path.display()))?;
    Ok(report)
}

fn build_app(common: &crate::CommonArgs, root: &str, lang: &str) -> Result<App> {
    let mut partial: PartialConfig = common.to_partial_config();
    if partial.mode.is_none() {
        partial.mode = Some(Mode::Vibe);
    }
    let coder_cfg = partial
        .resolve()
        .context("failed to resolve coder config for tui replay")?;
    let observer_cfg = RunConfig {
        mode: Mode::Observer,
        ..coder_cfg.clone()
    };
    let chat_cfg = RunConfig {
        mode: Mode::Chat,
        ..coder_cfg.clone()
    };
    Ok(App::new(
        coder_cfg,
        observer_cfg,
        chat_cfg,
        Some(root.to_string()),
        Some(root.to_string()),
        false,
        lang.to_string(),
        None,
    ))
}

fn case_messages(case: &TuiReplayCase) -> Vec<Message> {
    case.coder_messages
        .iter()
        .map(|m| Message::new_complete(map_role(m.role), m.content.clone()))
        .collect()
}

fn resolve_selector_and_reason(
    messages: &[Message],
    case: &TuiReplayCase,
) -> Result<(String, String)> {
    if let Some(selector) = case.selector.clone() {
        events::resolve_tui_meta_target(messages, &selector).map_err(anyhow::Error::msg)?;
        let reason = case
            .reason_hint
            .clone()
            .unwrap_or_else(|| "manual_replay".to_string());
        return Ok((selector, reason));
    }
    let Some((idx, reason)) = events::latest_replay_failure_target(messages) else {
        return Err(diagnostics::missing_target(case));
    };
    Ok((
        format!("msg:coder-{idx}"),
        case.reason_hint
            .clone()
            .unwrap_or_else(|| reason.to_owned()),
    ))
}

fn resolve_case_root(
    base_root_path: &Path,
    defaults: &TuiReplayDefaults,
    case: &TuiReplayCase,
) -> String {
    let raw = case
        .tool_root
        .clone()
        .or_else(|| defaults.tool_root.clone())
        .unwrap_or_else(|| base_root_path.to_string_lossy().into_owned());
    resolve_path(base_root_path, PathBuf::from(raw))
        .to_string_lossy()
        .into_owned()
}

fn render_observer_response(value: &Value) -> Result<String> {
    match value {
        Value::String(s) => Ok(s.clone()),
        _ => serde_json::to_string_pretty(value).context("failed to serialize observer_response"),
    }
}

fn evaluate_checks(
    case: &TuiReplayCase,
    outcome: &events::TuiNextActionReplayOutcome,
    metrics: &TuiReplayMetrics,
) -> Vec<TuiReplayCheckResult> {
    let observer_issue =
        crate::tui::suggestion::validation_issue_for_raw(&outcome.observer_raw_response);
    let observer_detail = |label: &str, ok: bool| {
        let mut detail = format!("{label}={ok}");
        if !ok {
            if let Some(issue) = observer_issue.as_ref() {
                detail.push_str(&format!("; observer_response: {issue}"));
            }
        }
        detail
    };
    case.checks
        .iter()
        .map(|check| match check {
            TuiReplayCheck::SuggestionParsed => TuiReplayCheckResult {
                label: "suggestion_parsed".to_string(),
                ok: metrics.suggestion_parsed,
                detail: observer_detail("suggestion_parsed", metrics.suggestion_parsed),
            },
            TuiReplayCheck::HintQueued => TuiReplayCheckResult {
                label: "hint_queued".to_string(),
                ok: metrics.hint_queued,
                detail: observer_detail("hint_queued", metrics.hint_queued),
            },
            TuiReplayCheck::ContractQueued => TuiReplayCheckResult {
                label: "contract_queued".to_string(),
                ok: metrics.contract_queued,
                detail: observer_detail("contract_queued", metrics.contract_queued),
            },
            TuiReplayCheck::SuggestionNotParsed => TuiReplayCheckResult {
                label: "suggestion_not_parsed".into(),
                ok: !metrics.suggestion_parsed,
                detail: format!("suggestion_parsed={}", metrics.suggestion_parsed),
            },
            TuiReplayCheck::HintNotQueued => TuiReplayCheckResult {
                label: "hint_not_queued".into(),
                ok: !metrics.hint_queued,
                detail: format!("hint_queued={}", metrics.hint_queued),
            },
            TuiReplayCheck::ObserverContains { value } => {
                let observed = outcome
                    .parsed_suggestion
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| outcome.observer_raw_response.clone());
                TuiReplayCheckResult {
                    label: format!("observer_contains:{value}"),
                    ok: observed.contains(value),
                    detail: format!("matched={}", observed.contains(value)),
                }
            }
            TuiReplayCheck::CoderSystemContains { value } => {
                let matched = outcome
                    .coder_preview_messages
                    .iter()
                    .filter(|m| m.role == "system")
                    .any(|m| m.content.contains(value));
                TuiReplayCheckResult {
                    label: format!("coder_system_contains:{value}"),
                    ok: matched,
                    detail: format!("matched={matched}"),
                }
            }
            TuiReplayCheck::ObserverPromptContains { value } => {
                let matched = outcome.observer_prompt.contains(value);
                TuiReplayCheckResult {
                    label: format!("observer_prompt_contains:{value}"),
                    ok: matched,
                    detail: format!("matched={matched}"),
                }
            }
            TuiReplayCheck::ObserverToolContains { value } => {
                let matched = outcome
                    .observer_tool_messages
                    .iter()
                    .any(|m| m.contains(value));
                TuiReplayCheckResult {
                    label: format!("observer_tool_contains:{value}"),
                    ok: matched,
                    detail: format!("matched={matched}"),
                }
            }
            TuiReplayCheck::TargetMessageContains { value } => {
                let matched = outcome
                    .target_message_id
                    .as_deref()
                    .unwrap_or("")
                    .contains(value);
                TuiReplayCheckResult {
                    label: format!("target_message_contains:{value}"),
                    ok: matched,
                    detail: serde_json::json!({
                        "matched": matched,
                        "selected_message_id": outcome.target_message_id,
                        "expected_id_fragment": value,
                    })
                    .to_string(),
                }
            }
            TuiReplayCheck::CoderWorkReturned { value } => {
                let matched = outcome
                    .coder_work_return
                    .as_deref()
                    .is_some_and(|text| text.contains(value));
                TuiReplayCheckResult {
                    label: format!("coder_work_returned:{value}"),
                    ok: matched,
                    detail: format!("returned={} matched={matched}", metrics.coder_work_returned),
                }
            }
            TuiReplayCheck::CoderWorkNotReturned => TuiReplayCheckResult {
                label: "coder_work_not_returned".into(),
                ok: !metrics.coder_work_returned,
                detail: format!("returned={}", metrics.coder_work_returned),
            },
        })
        .collect()
}

fn build_report(
    spec_path: PathBuf,
    out_dir: PathBuf,
    cases: Vec<TuiReplayCaseReport>,
) -> TuiReplayReport {
    let total = cases.len();
    let passed = cases.iter().filter(|c| c.ok).count();
    let failed = total.saturating_sub(passed);
    let passed_ids = cases
        .iter()
        .filter(|c| c.ok)
        .map(|c| c.id.clone())
        .collect();
    let failed_ids = cases
        .iter()
        .filter(|c| !c.ok)
        .map(|c| c.id.clone())
        .collect();
    TuiReplayReport {
        version: 1,
        spec_path,
        out_dir,
        summary: TuiReplaySummary {
            total,
            passed,
            failed,
            passed_ids,
            failed_ids,
        },
        cases,
    }
}

#[cfg(test)]
pub(crate) fn replay_spec_for_test(
    path: &Path,
    root: &Path,
    out_dir: &Path,
) -> Result<TuiReplayReport> {
    use clap::Parser;
    let common = crate::CommonArgs::try_parse_from([
        "spiral-coder",
        "--provider",
        "openai",
        "--model",
        "offline-replay-fixture",
        "--base-url",
        "http://127.0.0.1:9/v1",
    ])?;
    let spec = load_spec(path)?;
    let cases = spec
        .cases
        .iter()
        .enumerate()
        .map(|(index, case)| run_case(index, &common, &spec.defaults, case, path, root, out_dir))
        .collect::<Result<Vec<_>>>()?;
    Ok(build_report(
        path.to_path_buf(),
        out_dir.to_path_buf(),
        cases,
    ))
}

fn load_spec(path: &Path) -> Result<TuiReplaySpec> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read tui replay spec: {}", path.display()))?;
    let spec: TuiReplaySpec = serde_json::from_str(&text)
        .map_err(|error| diagnostics::parse_error(path, &text, error))?;
    if spec.version != 1 {
        anyhow::bail!(
            "unsupported tui replay spec version {} (expected 1)",
            spec.version
        );
    }
    if spec.cases.is_empty() {
        anyhow::bail!("tui replay spec contains no cases");
    }
    for case in &spec.cases {
        validate_case(case).map_err(|error| {
            diagnostics::case_input_error(
                path,
                &std::env::current_dir().unwrap_or_default(),
                case,
                error,
            )
        })?;
    }
    Ok(spec)
}

fn validate_case(case: &TuiReplayCase) -> Result<()> {
    if case.checks.is_empty() {
        anyhow::bail!(
            "tui replay case '{}' requires at least one top-level checks entry; nested replay.checks or observer_response.checks is not part of the case schema.\n\
Error: tui-replay checks must be a nonempty array on the case object, alongside id, coder_messages and observer_response. Move misplaced intended assertions to that array; an empty checks array does not repair this error. Preserve existing cases and assertions.",
            case.id
        );
    }
    if let Some(budget) = &case.work_budget {
        anyhow::ensure!(
            budget.request_limit >= 1,
            "tui replay case '{}': work_budget.request_limit must be at least 1",
            case.id
        );
        let spent = budget
            .spent_coder_requests
            .saturating_add(budget.spent_observer_requests);
        anyhow::ensure!(
            spent <= budget.request_limit,
            "tui replay case '{}': spent requests ({spent}) exceed work_budget.request_limit ({})",
            case.id,
            budget.request_limit
        );
    }
    if let Some(start) = case.chain_round_start {
        anyhow::ensure!(
            start <= case.session_messages.len(),
            "tui replay case '{}': chain_round_start ({start}) is past the end of session_messages ({})",
            case.id,
            case.session_messages.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;

fn save_report(path: &Path, report: &TuiReplayReport) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .with_context(|| format!("failed to create replay report dir: {}", parent.display()))?;
    std::fs::write(path, serde_json::to_string_pretty(report)?)
        .with_context(|| format!("failed to write replay report: {}", path.display()))?;
    Ok(())
}

fn resolve_path(base_root: &Path, path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        base_root.join(path)
    }
}

fn sanitize_case_id(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    let mut prev_dash = false;
    for ch in id.trim().chars() {
        let good = ch.is_ascii_alphanumeric() || ch == '_' || ch == '-';
        let mapped = if good { ch } else { '-' };
        if mapped == '-' {
            if prev_dash {
                continue;
            }
            prev_dash = true;
            out.push('-');
        } else {
            prev_dash = false;
            out.push(mapped.to_ascii_lowercase());
        }
    }
    let out = out.trim_matches('-');
    if out.is_empty() {
        "case".to_string()
    } else {
        out.to_string()
    }
}

fn map_role(role: TuiReplayMessageRole) -> Role {
    match role {
        TuiReplayMessageRole::User => Role::User,
        TuiReplayMessageRole::Assistant => Role::Assistant,
        TuiReplayMessageRole::Tool => Role::Tool,
    }
}
