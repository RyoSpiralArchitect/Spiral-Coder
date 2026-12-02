use super::*;

const EXAMPLE: &str = "import subprocess
import unittest
class Check(unittest.TestCase):
    def test_value(self):
        for mode in ('open', 'resumed'):
            good = arrange(mode)
            child = subprocess.run([program, good], capture_output=True)
            self.assertEqual(child.returncode, 0, mode)
        bad = arrange('open')
        bad.change(1)
        child = subprocess.run([program, bad], capture_output=True)
        self.assertNotEqual(child.returncode, 0)
        self.assertEqual(child.stdout, b'')
        self.assertTrue(child.stderr.strip())
";

fn observe(t: &mut Trace, expected: &str, body: &str) {
    std::fs::write(t.path.join(FILE), body).unwrap();
    let stderr = format!(
        "FAIL: test_value (test_failure.Check.test_value)\n  File \"{}\", line 12, in test_value\nAssertionError: {expected}\n\nRan 1 test in 0.12s\n\nFAILED (failures=1)\n",
        t.path.join(FILE).display()
    );
    let output = agent::inject_cwd(
        &agent::build_failed_tool_output("", &stderr, 1),
        &format!("cwd: {}", t.path.display()),
        None,
    );
    t.append("failed", "exec", json!({"command":CHECK}), output);
    assert!(t.view().is_none());
    t.read("test-read");
}

#[test]
fn process_rejection_quotes_the_valid_cases_and_keeps_stream_assertions_unmeasured() {
    let mut t = Trace::new();
    observe(&mut t, "0 == 0", EXAMPLE);
    let f = t.view().unwrap();
    assert!(f.should_yield());
    let val = json!(f);
    assert_eq!(val["latest_failure_call_id"], "failed");
    assert_eq!(val["diagnostic_read_call_id"], "test-read");
    assert!(val.get("comparison_check_id").is_none());
    let p = &val["process_rejection"];
    assert_eq!(p["assertion_line"], 12);
    assert_eq!(p["observed_returncode"], 0);
    assert_eq!(p["source_start_line"], 9);
    assert!(p["source"].as_str().unwrap().contains("bad.change(1)"));
    assert_eq!(p["earlier_acceptance_source"]["start_line"], 5);
    assert!(p["earlier_acceptance_source"]["source"]
        .as_str()
        .unwrap()
        .contains("('open', 'resumed')"));
    assert_eq!(
        p["following_assertions"],
        json!([
            "self.assertEqual(child.stdout, b'')",
            "self.assertTrue(child.stderr.strip())"
        ])
    );
    std::fs::remove_file(t.path.join(FILE)).unwrap();
    let req = crate::observer_action::evaluate(
        serde_json::from_value(json!({
            "packet":{"tool_root":t.root()},"messages":t.messages,"test_command":CHECK
        }))
        .unwrap(),
    );
    assert_eq!(
        req.packet["task_obligations"]["diagnostic_followup"]["process_rejection"],
        *p
    );
    let cwd = t.path.display().to_string();
    t.append(
        "pass",
        "exec",
        json!({"command":CHECK}),
        format!("OK (exit 0)\ncwd: {cwd}\n"),
    );
    assert!(t.view().is_none());
}

#[test]
fn process_rejection_needs_the_matching_assertion_and_subprocess_source() {
    for (reason, source) in [
        ("1 == 1", EXAMPLE.to_owned()),
        (
            "0 == 0",
            EXAMPLE.replace(
                "assertNotEqual(child.returncode",
                "assertNotEqual(other.returncode",
            ),
        ),
        ("0 == 0", EXAMPLE.replace("subprocess.run", "records.get")),
        (
            "0 == 0",
            EXAMPLE.replace(
                "assertNotEqual(child.returncode",
                "assertEqual(child.returncode",
            ),
        ),
    ] {
        let mut t = Trace::new();
        observe(&mut t, reason, &source);
        assert!(t
            .view()
            .is_none_or(|f| json!(f)["process_rejection"].is_null()));
    }
}

#[test]
fn subprocess_rejection_does_not_associate_a_fixture_generator_with_the_cli() {
    let mut trace = Trace::new();
    let source = EXAMPLE.replace("[program, good]", "[generator, good]");
    observe(&mut trace, "0 == 0", &source);
    let receipt = json!(trace.view().unwrap());
    assert_eq!(receipt["process_rejection"]["observed_returncode"], 0);
    assert!(receipt["process_rejection"]["earlier_acceptance_source"].is_null());
}
