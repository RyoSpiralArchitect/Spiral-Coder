"""Regression checks for token and time accounting across a blocked handoff."""
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from measure_coupled_run import observer_signals, report_metrics


def save(path, payload):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload), encoding="utf-8")


class CoupledRunMetricsTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.first = self.root / "iteration-01"
        self.second = self.root / "iteration-02"
        self.row = {"directory": self.first.name, "task_id": "round-1",
                    "task_requests": 1, "wire_requests": 2}
        self.manifest = {"iterations": [self.row], "task_requests": 1, "wire_requests": 2,
                         "stop_reason": "iteration_limit"}
        # A missing charge on an older receipt is Task under native serde defaults.
        self.work = {"task_id": "round-1", "requests": [
            {"id": 0, "role": "coder", "estimated_input_tokens": 45, "duration_ms": 50,
             "provider_usage": {"prompt_tokens": 31, "completion_tokens": 9}},
            {"id": 1, "role": "observer", "charge": "transport", "estimated_input_tokens": 15,
             "duration_ms": 20, "provider_usage": {"prompt_tokens": 14, "completion_tokens": 0}},
        ]}
        self.report = {"termination": "blocked", "completed": False, "wall_elapsed_ms": 300,
                       "role_requests": {"coder": 1, "observer": 1}, "work": self.work}
        self.pending = {"task_id": "round-2", "requests": [
            {"id": 0, "role": "coder", "charge": "task", "estimated_input_tokens": 7,
             "duration_ms": None, "provider_usage": None, "status": "in_flight"},
        ]}
        save(self.root / "iterations.json", self.manifest)
        save(self.first / "report.json", self.report)

    def test_observer_coverage_excludes_transport_and_counts_one_offer_per_request(self):
        self.assertIsNone(report_metrics(self.root)["observer_signals"])
        cases = [
            dict(cue="normal", count_operands="primary", omitted_count="summary_only",
                 repeated_flag="missing", supplemented=True),
            dict(cue="remind", patch_preview="mismatch", supplemented=False),
            dict(cue="refocus", count_operands="primary", omitted_count="primary",
                 repeated_flag="primary", supplemented=False),
        ]
        for i, sample in enumerate(cases, 2):
            self.work["requests"].append(dict(id=i, role="observer", status="completed",
                                              observer_signal=sample))
        for obj in [self.row, self.manifest]:
            obj.update(task_requests=4, wire_requests=5)
        self.report["role_requests"]["observer"] = 4
        save(self.first / "report.json", self.report)
        save(self.root / "iterations.json", self.manifest)
        measured = report_metrics(self.root)
        signals = measured["observer_signals"]
        self.assertEqual(signals, measured["iterations"][0]["observer_signals"])
        self.assertEqual(signals["observer_requests"], 4)
        self.assertEqual(signals["sampled_requests"], 3)
        self.assertEqual(signals["contrast_requests"], 2)
        self.assertEqual(signals["primary_fraction"], 0.5)
        self.assertIsNone(signals["omission_control_fraction"])
        self.assertEqual(signals["native_supplements"], 1)
        self.assertEqual(signals["cue_sequence"], ["normal", "remind", "refocus"])
        self.assertEqual(signals["sample_wire_indices"], [2, 3, 4])
        self.assertEqual(signals["cue_changes"], {"stronger": 2, "steady": 0, "weaker": 0})
        self.assertEqual(signals["by_signal"]["omitted_count"], {"primary": 1, "summary_only": 1})
        self.assertEqual(signals["by_signal"]["patch_preview"], {"mismatch": 1})
        cases[1]["cue"] = "suggested_by_model"
        save(self.first / "report.json", self.report)
        with self.assertRaisesRegex(ValueError, "Observer signal"):
            report_metrics(self.root)

    def test_reject_signal_on_transport_or_coder_wire(self):
        for index in (0, 1):
            wire = self.work["requests"][index]
            wire.update(status="completed", observer_signal=dict(
                cue="normal", output_pair="primary", supplemented=False))
            save(self.first / "report.json", self.report)
            with self.assertRaisesRegex(ValueError, "Observer signal"):
                report_metrics(self.root)
            del wire["observer_signal"]

    def test_verbal_counts_literal_sum_and_control_have_separate_denominators(self):
        def observer(**sample):
            return dict(role="observer", status="completed", charge="task",
                        observer_signal=dict(cue="normal", supplemented=False, **sample))

        quantity = dict(count_operands="primary", omitted_count="missing")
        series = [
            observer(**quantity, omission_control="primary"),
            observer(**quantity, omission_control="missing"),
            observer(count_operands="primary", omitted_count="primary", omission_control="summary_only"),
            observer(patch_preview="changes"),
        ]
        series[2]["observer_signal"]["supplemented"] = True
        metric = observer_signals(series)
        self.assertEqual(metric["primary_fraction"], 1 / 3)
        self.assertEqual(metric["operand_fraction"], 1)
        self.assertEqual(metric["sum_fraction"], 1 / 3)
        self.assertEqual(metric["omission_control_fraction"], 1 / 3)
        self.assertEqual(metric["native_supplements"], 1)
        for invalid in [observer(omission_control="primary"), observer(**quantity, omission_control="bad")]:
            with self.assertRaisesRegex(ValueError, "Observer signal"):
                observer_signals([invalid])

    def test_recorded_cue_changes_skip_unmeasured_requests_and_stop_at_last_sample(self):
        def observer(level):
            return dict(role="observer", status="completed", charge="task",
                        observer_signal=dict(cue=level, output_pair="primary", supplemented=False))

        one = [observer("refocus")]
        self.assertIsNone(observer_signals(one)["cue_changes"])
        series = one + [dict(role="coder"), observer("remind"), observer("remind"), observer("normal")]
        measured = observer_signals(series)
        self.assertEqual(measured["sample_wire_indices"], [0, 2, 3, 4])
        self.assertEqual(measured["cue_changes"], {"stronger": 0, "steady": 1, "weaker": 2})

    def test_reports_per_role_and_preserves_unknowns_across_rounds(self):
        self.manifest.update(
            stop_reason="interrupted", task_requests=2, wire_requests=3,
            interrupted_iteration={"directory": self.second.name, "task_requests": 1, "wire_requests": 1},
        )
        save(self.root / "iterations.json", self.manifest)
        ledger = self.second / "state" / "tui-work.json"
        save(ledger, self.pending)
        result = report_metrics(self.root)
        self.assertEqual(result["iterations"][0]["usage"]["provider_input_tokens"], 45)
        self.assertEqual(result["iterations"][0]["roles"]["observer"]["provider_output_tokens"], 0)
        self.assertEqual(result["usage"]["charges"], {"task": 2, "transport": 1})
        self.assertEqual(result["usage"]["requests_with_input_and_output"], 2)
        self.assertEqual(result["usage"]["wire_requests"], 3)
        self.assertEqual(result["usage"]["estimated_input_tokens"], 67)
        self.assertIsNone(result["usage"]["provider_output_tokens"])
        self.assertIsNone(result["sum_iteration_wall_ms"])
        ledger.unlink()
        self.assertIsNone(report_metrics(self.root)["usage"])

    def test_stale_fully_measured_report_cannot_hide_an_unmeasured_request(self):
        self.work["requests"][1]["provider_usage"] = None
        save(self.first / "state" / "tui-work.json", self.work)
        for size in (0, 1):
            with self.subTest(size=size):
                self.report["work"] = {**self.work, "requests": self.work["requests"][:size]}
                self.report["role_requests"] = {"coder": size, "observer": 0}
                save(self.first / "report.json", self.report)
                with self.assertRaisesRegex(ValueError, "durable request ledger"):
                    report_metrics(self.root)

    def test_consistent_total_cannot_hide_a_wrong_round_count(self):
        for counts in ({"wire_requests": 1}, {"task_requests": 2}):
            with self.subTest(counts=counts):
                manifest = {**self.manifest, **counts, "iterations": [{**self.row, **counts}]}
                save(self.root / "iterations.json", manifest)
                with self.assertRaisesRegex(ValueError, "iteration counts"):
                    report_metrics(self.root)
        self.manifest["task_requests"] = 0
        save(self.root / "iterations.json", self.manifest)
        with self.assertRaisesRegex(ValueError, "Manifest totals"):
            report_metrics(self.root)

    def test_wrong_task_duplicate_id_and_wrong_role_counts(self):
        self.work["task_id"] = "different-round"
        save(self.first / "report.json", self.report)
        with self.assertRaisesRegex(ValueError, "task identity"):
            report_metrics(self.root)
        self.work["task_id"] = "round-1"
        self.work["requests"][1]["id"] = 0
        save(self.first / "report.json", self.report)
        with self.assertRaisesRegex(ValueError, "ID sequence"):
            report_metrics(self.root)
        self.work["requests"][1]["id"] = 1
        self.report["role_requests"] = {"coder": 2, "observer": 0}
        save(self.first / "report.json", self.report)
        with self.assertRaisesRegex(ValueError, "role counts"):
            report_metrics(self.root)

    def test_active_round_counts_are_excluded_from_manifest_and_included_in_usage(self):
        self.manifest.update(active_iteration=self.second.name, stop_reason=None)
        save(self.root / "iterations.json", self.manifest)
        self.assertIsNone(report_metrics(self.root)["usage"])
        save(self.second / "state" / "tui-work.json", self.pending)
        usage = report_metrics(self.root)["usage"]
        self.assertEqual(usage["wire_requests"], 3)
        self.assertEqual(usage["requests_with_input_and_output"], 2)
        self.assertIsNone(usage["provider_input_tokens"])

    def test_partial_report_falls_back_to_ledger_only_before_finalization(self):
        save(self.second / "state" / "tui-work.json", self.pending)
        for state in [
            {"stop_reason": None, "active_iteration": self.second.name},
            {"stop_reason": "interrupted", "wire_requests": 3, "task_requests": 2,
             "interrupted_iteration": {"directory": self.second.name, "wire_requests": 1,
                                       "task_requests": 1}},
        ]:
            with self.subTest(state=state):
                save(self.root / "iterations.json", {**self.manifest, **state})
                for cut in (b'{"work":', b'{"text":"\xe3'):
                    (self.second / "report.json").write_bytes(cut)
                    result = report_metrics(self.root)
                    self.assertEqual(result["iterations"][0]["usage"]["provider_input_tokens"], 45)
                    pending = result["iterations"][1]
                    self.assertIsNone(pending["termination"])
                    self.assertIsNone(pending["wall_elapsed_ms"])
                    self.assertEqual(pending["usage"]["wire_requests"], 1)
                    self.assertEqual(result["usage"]["wire_requests"], 3)

        (self.first / "report.json").write_text('{"work":', encoding="utf-8")
        save(self.first / "state" / "tui-work.json", self.work)
        with self.assertRaises(json.JSONDecodeError):
            report_metrics(self.root)

    def test_unavailable_interrupted_accounting_stays_unknown(self):
        self.manifest.update(
            wire_requests=None, task_requests=None, stop_reason="interrupted",
            interrupted_iteration={"directory": self.second.name, "task_requests": None,
                                   "wire_requests": None},
        )
        save(self.root / "iterations.json", self.manifest)
        self.assertIsNone(report_metrics(self.root)["usage"])
        ledger = self.second / "state" / "tui-work.json"
        ledger.parent.mkdir(parents=True)
        for partial in (json.dumps(self.pending), '{"task_id":"round-2"}', '{"requests":['):
            with self.subTest(partial=partial):
                ledger.write_text(partial, encoding="utf-8")
                result = report_metrics(self.root)
                self.assertIsNone(result["usage"])
                self.assertIsNone(result["iterations"][1]["usage"])
                self.assertEqual(result["iterations"][0]["usage"]["provider_input_tokens"], 45)

    def test_interrupted_round_with_confirmed_counts_still_validates_its_ledger(self):
        self.manifest.update(
            wire_requests=3, task_requests=2, stop_reason="interrupted",
            interrupted_iteration={"directory": self.second.name, "task_requests": 1,
                                   "wire_requests": 1},
        )
        save(self.root / "iterations.json", self.manifest)
        ledger = self.second / "state" / "tui-work.json"
        ledger.parent.mkdir(parents=True)
        ledger.write_text('{"requests":[', encoding="utf-8")
        with self.assertRaises(json.JSONDecodeError):
            report_metrics(self.root)
        save(ledger, {**self.pending, "requests": []})
        with self.assertRaisesRegex(ValueError, "Manifest iteration counts"):
            report_metrics(self.root)

    def test_ledger_without_report_preserves_unknown_provider_fields(self):
        self.work["requests"][0]["provider_usage"] = {"completion_tokens": 4}
        self.work["requests"][1]["provider_usage"] = "unsupported"
        save(self.root / "state" / "tui-work.json", self.work)
        (self.root / "iterations.json").unlink()
        usage = report_metrics(self.root)["usage"]
        self.assertEqual(usage["wire_requests"], 2)
        self.assertEqual(usage["requests_with_input_and_output"], 0)
        self.assertIsNone(usage["provider_input_tokens"])
        self.assertIsNone(usage["provider_output_tokens"])

    def test_native_defaults_compare_across_snapshot_versions(self):
        save(self.first / "state" / "tui-work.json", self.work)
        self.work["requests"][0].update(charge="task", transport_rejection=None)
        self.work["requests"][1]["transport_rejection"] = None
        save(self.first / "report.json", self.report)
        self.assertEqual(report_metrics(self.root)["usage"]["wire_requests"], 2)

    def test_same_length_snapshots_must_agree_on_measurements(self):
        save(self.first / "state" / "tui-work.json", self.work)
        self.work["requests"][1]["provider_usage"]["completion_tokens"] = False
        save(self.first / "report.json", self.report)
        with self.assertRaisesRegex(ValueError, "durable request ledger"):
            report_metrics(self.root)

    def test_free_form_fields_do_not_enter_the_public_summary(self):
        for field in ("termination", "completed", "wall_elapsed_ms"):
            with self.subTest(field=field):
                save(self.first / "report.json", {**self.report, field: "private marker"})
                with self.assertRaisesRegex(ValueError, "Invalid native") as error:
                    report_metrics(self.root)
                self.assertNotIn("private marker", str(error.exception))
