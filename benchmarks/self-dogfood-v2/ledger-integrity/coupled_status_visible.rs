use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn write(path: &Path, value: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

fn work(requests: Value) -> Value {
    json!({
        "task_id": "visible-round",
        "root": "visible status fixture",
        "started_at_ms": 0,
        "request_limit": 8,
        "requests": requests,
        "assists": [],
    })
}

fn fixture(run: &Path, durable_requests: Value) {
    write(
        &run.join("iterations.json"),
        &json!({
            "version": 1,
            "max_iterations": 2,
            "max_task_requests_per_iteration": 8,
            "max_task_requests": 16,
            "max_wire_requests": 16,
            "completed": false,
            "stop_reason": "iteration_limit",
            "iterations": [{
                "iteration": 1,
                "directory": "iteration-01",
                "task_id": "visible-round",
                "termination": "budget_exhausted",
                "completed": false,
                "task_requests": 0,
                "wire_requests": 0,
                "progress": {},
            }],
            "task_requests": 0,
            "wire_requests": 0,
        }),
    );
    write(
        &run.join("iteration-01/state/tui-work.json"),
        &work(durable_requests),
    );
    write(
        &run.join("iteration-01/report.json"),
        &json!({
            "version": 1,
            "completed": false,
            "termination": "budget_exhausted",
            "work": work(json!([{
                "id": 0,
                "role": "coder",
                "estimated_input_tokens": 10,
                "provider_usage": null,
                "duration_ms": 3,
                "status": "completed",
                "charge": "task",
            }])),
        }),
    );
}

fn status(run: &Path) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_spiral-coder"))
        .current_dir(run)
        .env_remove("SPIRAL_CODER_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("MISTRAL_API_KEY")
        .env_remove("GEMINI_API_KEY")
        .env_remove("GOOGLE_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .args(["coupled-status", "--run-dir"])
        .arg(run)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn malformed_durable_requests_are_unknown_even_with_a_valid_report() {
    let run = tempfile::tempdir().unwrap();
    fixture(run.path(), json!({"receipts": []}));
    let result = status(run.path());
    let ledger = &result["iterations"][0]["ledger"];
    assert_eq!(
        ledger["unreadable"], true,
        "a malformed requests collection must be diagnosed"
    );
    assert_eq!(ledger["present"], false);
    assert_eq!(ledger["source"], "state/tui-work.json");
    for metric in ["task_requests", "wire_requests", "pending_requests"] {
        assert_eq!(ledger[metric], Value::Null, "{metric}");
        assert_eq!(result["totals"][metric], Value::Null, "{metric}");
    }
    let issues = result["qualification"]["issues"].as_array().unwrap();
    assert!(issues
        .iter()
        .filter_map(Value::as_str)
        .any(|issue| issue.contains("requests")));
}

#[test]
fn empty_durable_requests_attest_to_zero_spend() {
    let run = tempfile::tempdir().unwrap();
    fixture(run.path(), json!([]));
    let result = status(run.path());
    let ledger = &result["iterations"][0]["ledger"];
    assert_eq!(ledger["present"], true);
    assert_eq!(ledger["source"], "state/tui-work.json");
    for metric in ["task_requests", "wire_requests", "pending_requests"] {
        assert_eq!(ledger[metric], 0, "{metric}");
        assert_eq!(result["totals"][metric], 0, "{metric}");
    }
    assert_eq!(result["qualification"]["issues"], json!([]));
}
