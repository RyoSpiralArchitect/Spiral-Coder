"""Regression checks for token and time accounting across a blocked handoff."""
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from measure_coupled_run import report_metrics


class CoupledRunMetricsTest(unittest.TestCase):
    def test_reports_per_role_and_preserves_unknowns_across_rounds(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            first, second = ("iteration-01", "iteration-02")
            (root / first).mkdir()
            ledger = root / second / "state" / "tui-work.json"
            ledger.parent.mkdir(parents=True)
            (root / "iterations.json").write_text(json.dumps({
                "iterations": [{"directory": first}], "stop_reason": "interrupted",
                "interrupted_iteration": {"directory": second},
            }))
            (root / first / "report.json").write_text(json.dumps({
                "termination": "blocked", "completed": False, "wall_elapsed_ms": 300,
                "work": {"requests": [
                    {"role": "coder", "charge": "task", "estimated_input_tokens": 45,
                     "duration_ms": 50, "provider_usage": {"prompt_tokens": 31, "completion_tokens": 9}},
                    {"role": "observer", "charge": "transport", "estimated_input_tokens": 15,
                     "duration_ms": 20, "provider_usage": {"prompt_tokens": 14, "completion_tokens": 0}},
                ]},
            }))
            ledger.write_text(json.dumps({"requests": [
                {"role": "coder", "charge": "task", "estimated_input_tokens": 7,
                 "provider_usage": None, "duration_ms": None},
            ]}))
            result = report_metrics(root)
            self.assertEqual(result["iterations"][0]["usage"]["provider_input_tokens"], 45)
            self.assertEqual(result["iterations"][0]["roles"]["observer"]["provider_output_tokens"], 0)
            self.assertEqual(result["usage"]["requests_with_input_and_output"], 2)
            self.assertEqual(result["usage"]["wire_requests"], 3)
            self.assertEqual(result["usage"]["estimated_input_tokens"], 67)
            self.assertIsNone(result["usage"]["provider_output_tokens"])
            self.assertIsNone(result["sum_iteration_wall_ms"])
            ledger.unlink()
            self.assertIsNone(report_metrics(root)["usage"])
