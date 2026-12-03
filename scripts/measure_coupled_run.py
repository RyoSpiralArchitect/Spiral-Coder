"""Read token counts and timings from a native coupled-run output directory.

Run after the process has stopped. Provider counts are exact only when every
request supplied that field. Wire estimates are reported separately. Round
times exclude compilation, independent verification and inter-round setup.
"""
import argparse
from collections import Counter
import json
from pathlib import Path


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def complete_sum(values):
    values = list(values)
    if any(type(value) is not int or value < 0 for value in values):
        return None
    return sum(values)


def provider_tokens(receipt, field):
    usage = receipt.get("provider_usage") or {}
    return usage.get(field)


def measure(requests):
    # These are the OpenAI Chat Completions field names. Other provider usage
    # schemas may account for cached input separately and are left unconverted.
    measured = [r for r in requests if complete_sum(
        [provider_tokens(r, "prompt_tokens"), provider_tokens(r, "completion_tokens")]
    ) is not None]
    return {
        "wire_requests": len(requests),
        "charges": dict(Counter(r.get("charge", "unknown") for r in requests)),
        "requests_with_input_and_output": len(measured),
        "provider_input_tokens": complete_sum(provider_tokens(r, "prompt_tokens") for r in requests),
        "provider_output_tokens": complete_sum(provider_tokens(r, "completion_tokens") for r in requests),
        "estimated_input_tokens": complete_sum(r.get("estimated_input_tokens") for r in requests),
        "sum_request_duration_ms": complete_sum(r.get("duration_ms") for r in requests),
    }


def report_metrics(directory):
    manifest_path = directory / "iterations.json"
    manifest = read(manifest_path) if manifest_path.exists() else None
    names = [None]
    if manifest is not None:
        names = [row["directory"] for row in manifest["iterations"]]
        interrupted = manifest.get("interrupted_iteration") or {}
        pending = interrupted.get("directory") or manifest.get("active_iteration")
        if pending is not None:
            names.append(pending)
        if names != [f"iteration-{i:02}" for i in range(1, len(names) + 1)]:
            raise ValueError("Invalid native iteration sequence")

    all_requests = []
    rows = []
    complete_ledgers = True
    for name in names:
        root = directory / name if name else directory
        report_path = root / "report.json"
        report = read(report_path) if report_path.is_file() else {}
        work = report.get("work")
        ledger = root / "state" / "tui-work.json"
        if work is None and ledger.is_file():
            work = read(ledger)
        requests = work.get("requests") if work is not None else None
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
            "roles": {role: measure([r for r in requests if r["role"] == role])
                      for role in sorted({r["role"] for r in requests})} if requests is not None else None,
        })
    return {
        "stop_reason": manifest.get("stop_reason") if manifest is not None else rows[0]["termination"],
        "sum_iteration_wall_ms": complete_sum(row["wall_elapsed_ms"] for row in rows),
        "usage": measure(all_requests) if complete_ledgers else None,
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
