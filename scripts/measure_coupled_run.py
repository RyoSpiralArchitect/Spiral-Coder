"""Read token counts and timings from a native coupled-run output directory.

Run after the process has stopped. Provider counts are exact only when every
request supplied that field. Wire estimates are reported separately. Round
times exclude compilation, independent verification and inter-round setup.
"""
import argparse
from collections import Counter
import json
from pathlib import Path

TERMINATIONS = ("completed", "blocked", "budget_exhausted", "observer_unavailable",
                "report_incomplete", "interrupted")
STOP_REASONS = TERMINATIONS + ("iteration_limit", "no_new_edit_or_verification",
                               "user_refusal", "original_prompt_changed")


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def complete_sum(values):
    values = list(values)
    if any(type(value) is not int or value < 0 for value in values):
        return None
    return sum(values)


def provider_tokens(receipt, field):
    usage = receipt.get("provider_usage")
    return usage.get(field) if isinstance(usage, dict) else None


def measure(requests):
    # These are the OpenAI Chat Completions field names. Other provider usage
    # schemas may account for cached input separately and are left unconverted.
    measured = [r for r in requests if complete_sum(
        [provider_tokens(r, "prompt_tokens"), provider_tokens(r, "completion_tokens")]
    ) is not None]
    return {
        "wire_requests": len(requests),
        "charges": dict(Counter(r.get("charge", "task") for r in requests)),
        "requests_with_input_and_output": len(measured),
        "provider_input_tokens": complete_sum(provider_tokens(r, "prompt_tokens") for r in requests),
        "provider_output_tokens": complete_sum(provider_tokens(r, "completion_tokens") for r in requests),
        "estimated_input_tokens": complete_sum(r.get("estimated_input_tokens") for r in requests),
        "sum_request_duration_ms": complete_sum(r.get("duration_ms") for r in requests),
    }


def observer_signals(requests):
    """Report observable communication separately from uptake and completion."""
    offered = ("omitted_count", "omission_control", "repeated_flag", "output_pair")
    placements = ("primary", "summary_only", "missing")
    previews = ("changes", "unchanged", "mismatch")
    cues = ("normal", "remind", "refocus")

    def anchors(s):
        return (s.get("omission_control", s.get("omitted_count")), s.get("repeated_flag"))

    samples, indices = [], []
    for index, r in enumerate(requests):
        s = r.get("observer_signal")
        if s is None:
            continue
        if (r["role"] != "observer" or r.get("status") != "completed"
                or r["charge"] != "task" or r.get("transport_rejection") is not None
                or r.get("stream_interruption") is not None
                or not isinstance(s, dict) or s.get("cue") not in cues
                or type(s.get("supplemented")) is not bool
                or any(k in s and s[k] not in placements for k in (*offered, "count_operands"))
                or ("patch_preview" in s and s["patch_preview"] not in previews)
                or not any(k in s for k in (*offered, "patch_preview"))
                or ("count_operands" in s) != ("omitted_count" in s)
                or ("omission_control" in s and "omitted_count" not in s)
                or (s["supplemented"] and not any(v in ("summary_only", "missing") for v in anchors(s)))):
            raise ValueError("Invalid Observer signal or request binding")
        samples.append(s)
        indices.append(index)
    if not samples:
        return None
    contrasts = [s for s in samples if any(k in s for k in offered)]
    # Older samples only offered the sum. A new sum alone is partial,
    # even when it matches the literal equation in the prompt.
    primary = sum("primary" in (*anchors(s), s.get("output_pair")) for s in contrasts)

    def primary_fraction(key):
        values = [s[key] for s in samples if key in s]
        return values.count("primary") / len(values) if values else None

    # Compare actually recorded cue strengths. Do not invent a following
    # decision for a final sample or infer a result for a skipped wire.
    sequence = [s["cue"] for s in samples]
    levels = [cues.index(cue) for cue in sequence]
    steps = [b - a for a, b in zip(levels, levels[1:])]

    return {
        "observer_requests": sum(r["role"] == "observer" for r in requests),
        "sampled_requests": len(samples),
        "contrast_requests": len(contrasts),
        "primary_contrasts": primary,
        "primary_fraction": primary / len(contrasts) if contrasts else None,
        "operand_fraction": primary_fraction("count_operands"),
        "sum_fraction": primary_fraction("omitted_count"),
        "omission_control_fraction": primary_fraction("omission_control"),
        "native_supplements": sum(s["supplemented"] for s in samples),
        "sample_wire_indices": indices,
        "cue_sequence": sequence,
        "cue_changes": {
            "stronger": sum(d > 0 for d in steps),
            "steady": steps.count(0),
            "weaker": sum(d < 0 for d in steps),
        } if steps else None,
        "by_signal": {k: dict(Counter(s[k] for s in samples if k in s))
                      for k in ("count_operands", *offered, "patch_preview")},
    }


def counts(row):
    """Return the native manifest's (wire, task) counts, including unknown pairs."""
    wire, task = row["wire_requests"], row["task_requests"]
    if wire is None and task is None:
        return None
    if complete_sum((wire, task)) is None or task > wire:
        raise ValueError("Invalid native manifest request counts")
    return wire, task


def iteration_records(manifest):
    if manifest is None:
        return [{}]
    records = list(manifest["iterations"])
    if any(not isinstance(row.get("task_id"), str) or not row["task_id"] for row in records):
        raise ValueError("Missing finalized iteration identity")
    if manifest.get("stop_reason") not in (None, *STOP_REASONS):
        raise ValueError("Invalid native stop reason")
    totals = [counts(row) for row in records]
    if None in totals:
        raise ValueError("Missing finalized iteration counts")
    interrupted = manifest.get("interrupted_iteration")
    active = manifest.get("active_iteration")
    if interrupted is not None:
        if active is not None:
            raise ValueError("Iteration is both active and interrupted")
        records.append(interrupted)
        totals.append(counts(interrupted))
    elif active is not None:
        # An active round can already have receipts. Native manifest totals
        # include those only after the finalized or interrupted row is written.
        records.append({"directory": active})
    expected = None if None in totals else (
        sum(w for w, _ in totals), sum(t for _, t in totals)
    )
    if counts(manifest) != expected:
        raise ValueError("Manifest totals disagree with its iteration counts")
    if [row.get("directory") for row in records] != [
        f"iteration-{i:02}" for i in range(1, len(records) + 1)
    ]:
        raise ValueError("Invalid native iteration sequence")
    return records


def work_receipts(work):
    if not isinstance(work, dict) or not isinstance(work.get("task_id"), str):
        raise ValueError("Invalid native work identity")
    requests = work.get("requests")
    if not isinstance(requests, list):
        raise ValueError("Invalid native request ledger")
    normalized = []
    for index, request in enumerate(requests):
        # Native begin() assigns the current length on every wire attempt.
        if (not isinstance(request, dict) or type(request.get("id")) is not int
                or request["id"] != index):
            raise ValueError("Invalid native request ID sequence")
        if (request.get("role") not in ("coder", "observer")
                or request.get("charge", "task") not in ("task", "transport")):
            raise ValueError("Invalid coupled-run role or charge")
        # Older durable receipts omit default-valued fields reserialized by the report.
        normalized.append({**request, "charge": request.get("charge", "task"),
                           "transport_rejection": request.get("transport_rejection")})
    return work["task_id"], normalized


def iteration_requests(root, report, row):
    expected = counts(row) if "wire_requests" in row else None
    if "wire_requests" in row and expected is None:
        # Native interruption accounting could not recover this ledger.
        return None
    snapshots = []
    if report.get("work") is not None:
        snapshots.append(work_receipts(report["work"]))
    ledger = root / "state" / "tui-work.json"
    if ledger.is_file():
        snapshots.append(work_receipts(read(ledger)))
    if not snapshots:
        return None
    task_id, requests = snapshots[0]
    if len(snapshots) == 2:
        # JSON number/boolean types must match too: Python considers 1 == True.
        if json.dumps(snapshots[0], sort_keys=True) != json.dumps(snapshots[1], sort_keys=True):
            raise ValueError("Report and durable request ledger disagree")
    if "task_id" in row and row["task_id"] != task_id:
        raise ValueError("Manifest task identity disagrees with its ledger")
    if "role_requests" in report:
        roles = Counter(r["role"] for r in requests)
        reported = report["role_requests"]
        if (not isinstance(reported, dict) or set(reported) != {"coder", "observer"}
                or any(type(n) is not int or n != roles[role] for role, n in reported.items())):
            raise ValueError("Report role counts disagree with its ledger")
    if expected is not None:
        if expected != (len(requests), sum(r.get("charge", "task") == "task" for r in requests)):
            raise ValueError("Manifest iteration counts disagree with its ledger")
    return requests


def report_metrics(directory):
    manifest_path = directory / "iterations.json"
    manifest = read(manifest_path) if manifest_path.is_file() else None
    all_requests = []
    rows = []
    complete_ledgers = True
    for index, row in enumerate(iteration_records(manifest)):
        name = row.get("directory")
        root = directory / name if name else directory
        report_path = root / "report.json"
        try:
            report = read(report_path) if report_path.is_file() else {}
        except (json.JSONDecodeError, UnicodeDecodeError):
            # report.json may have been interrupted mid-write. Only the
            # appended, unfinalized round can fall back to its durable ledger.
            if manifest is None or index < len(manifest["iterations"]):
                raise
            report = {}
        if report.get("termination") not in (None, *TERMINATIONS):
            raise ValueError("Invalid native termination")
        if report.get("completed") is not None and type(report["completed"]) is not bool:
            raise ValueError("Invalid native completion flag")
        if report.get("wall_elapsed_ms") is not None and complete_sum([report["wall_elapsed_ms"]]) is None:
            raise ValueError("Invalid native iteration duration")
        if report and any(field in row and row[field] != report.get(field)
                          for field in ("termination", "completed")):
            raise ValueError("Manifest outcome disagrees with its report")
        requests = iteration_requests(root, report, row)
        if requests is None:
            complete_ledgers = False
        else:
            all_requests.extend(requests)
        rows.append({
            "directory": name,
            "termination": report.get("termination"),
            "completed": report.get("completed"),
            "wall_elapsed_ms": report.get("wall_elapsed_ms"),
            "usage": measure(requests) if requests is not None else None,
            "observer_signals": observer_signals(requests) if requests is not None else None,
            "roles": {role: measure([r for r in requests if r["role"] == role])
                      for role in sorted({r["role"] for r in requests})} if requests is not None else None,
        })
    return {
        "stop_reason": manifest.get("stop_reason") if manifest is not None else rows[0]["termination"],
        "sum_iteration_wall_ms": complete_sum(row["wall_elapsed_ms"] for row in rows),
        "usage": measure(all_requests) if complete_ledgers else None,
        "observer_signals": observer_signals(all_requests) if complete_ledgers else None,
        "iterations": rows,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_directory", type=Path)
    args = parser.parse_args()
    if not any((args.run_directory / name).is_file() for name in
               ("iterations.json", "report.json", "state/tui-work.json")):
        parser.error("Expected a coupled-run directory with a manifest, report or request ledger")
    print(json.dumps(report_metrics(args.run_directory), indent=2))
