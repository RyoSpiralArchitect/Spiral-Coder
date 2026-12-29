use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn store(dir: &Path, path: &str, body: Value) {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_vec_pretty(&body).unwrap()).unwrap();
}

fn two_rounds() -> Value {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let mut rows = vec![];
    for (i, cue) in ["normal", "refocus"].iter().enumerate() {
        let directory = format!("iteration-{:02}", i + 1);
        let task = format!("round-{}", i + 1);
        let requests = json!([
            {"id":0,"role":"coder","charge":"task","status":"completed","provider_usage":null},
            {"id":1,"role":"observer","charge":"task","status":"completed","provider_usage":null,
             "observer_signal":{"cue":cue,"patch_preview":"mismatch","supplemented":false}}
        ]);
        let work = json!({"task_id":task,"request_limit":8,"requests":requests,"assists":[]});
        if i == 0 {
            store(dir, &format!("{directory}/state/tui-work.json"), work);
        } else {
            store(
                dir,
                &format!("{directory}/report.json"),
                json!({"version":1,"work":work}),
            );
        }
        rows.push(json!({"iteration":i+1,"directory":directory,"task_id":task,
          "completed":false,"termination":"budget_exhausted","task_requests":2,"wire_requests":2,"progress":{}}));
    }
    store(
        dir,
        "iterations.json",
        json!({"version":1,"completed":false,"stop_reason":"iteration_limit",
        "iterations":rows,"task_requests":4,"wire_requests":4}),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_spiral-coder"))
        .current_dir(dir)
        .env("SPIRAL_CODER_NO_DOTENV", "1")
        .env_remove("OPENAI_API_KEY")
        .env_remove("MISTRAL_API_KEY")
        .env_remove("GEMINI_API_KEY")
        .env_remove("GOOGLE_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("SPIRAL_CODER_API_KEY")
        .args(["coupled-status", "--run-dir"])
        .arg(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn existing_counts_are_still_measured() {
    let output = two_rounds();
    assert_eq!(output["version"], 1);
    assert_eq!(output["totals"]["wire_requests"], 4);
    assert_eq!(output["iterations"][1]["ledger"]["source"], "report.json");
}

#[test]
fn expose_observer_cues_across_two_rounds() {
    let output = two_rounds();
    println!("{}", json!({"observer_cues":output["observer_cues"]}));
    assert_eq!(
        output["observer_cues"],
        json!({
            "sample_wire_indices":[1,3], "cue_sequence":["normal","refocus"],
            "cue_changes":{"stronger":1,"steady":0,"weaker":0}
        }),
        "missing cross-round Observer cue evidence"
    );
}
