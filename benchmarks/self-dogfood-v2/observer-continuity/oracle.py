"""Compare two local CLI builds using fresh, independent status fixtures."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile


def wire(cue=None, **changes):
    entry = dict(role="observer", charge="task", status="completed", provider_usage=None)
    if cue is not None:
        entry["observer_signal"] = dict(cue=cue, patch_preview="changes", supplemented=False)
    entry.update(changes)
    return entry


def trace(indices, levels, changes=None):
    if changes is not None:
        up, same, down = changes
        changes = dict(stronger=up, steady=same, weaker=down)
    return dict(sample_wire_indices=indices, cue_sequence=levels, cue_changes=changes)


LOW = "normal"
MID = "remind"
HIGH = "refocus"
VISIBLE = trace([1, 3], [LOW, HIGH], (1, 0, 0))


def scenarios():
    """Each expected value is independent of the status implementation."""
    coder = wire(role="coder")
    legacy = wire(MID)
    del legacy["charge"]
    yield "visible", [[coder, wire(LOW)], [coder, wire(HIGH)]], VISIBLE, dict(report=2)
    yield "old", [[coder, wire()]], None, {}
    yield "one-missing-charge", [[coder, legacy]], trace([1], [MID]), {}
    yield "no-final-transition", [[wire(MID), wire(), wire(MID)]], trace([0, 2], [MID, MID], (0, 1, 0)), {}
    yield "step-order", [[wire(HIGH), wire(LOW), coder, wire(MID)], [wire(MID), wire(LOW)]], trace(
        [0, 1, 3, 4, 5], [HIGH, LOW, MID, MID, LOW], (1, 1, 2)), {}
    yield "one-field-clean", [[wire(LOW), wire(HIGH, stream_interruption=None), wire(LOW)]], trace(
        [0, 1, 2], [LOW, HIGH, LOW], (1, 0, 1)), {}
    yield "one-field-interrupted", [[wire(LOW), wire(HIGH, stream_interruption="read_failed"), wire(LOW)]], trace(
        [0, 2], [LOW, LOW], (0, 1, 0)), {}
    ignored = [
        wire(MID, role="coder"), wire(LOW, status="in_flight_or_interrupted"),
        wire(HIGH, status="failed"), wire(MID, charge=None), wire(HIGH, charge="transport"),
        wire(MID, transport_rejection="observer_envelope"),
        wire(LOW, stream_interruption="read_failed"), wire("Normal"),
        wire(observer_signal="normal"), wire(observer_signal={"cue": 0}),
    ]
    yield "ineligible", [ignored + [wire(HIGH, transport_rejection=None, stream_interruption=None)]], trace(
        [len(ignored)], [HIGH]), {}
    yield "durable-wins", [[wire(MID)]], trace([0], [MID]), dict(stale_report=True)
    yield "report-only", [[wire(LOW), coder]], trace([0], [LOW]), dict(report=1)
    yield "active", [[wire(MID)], [coder, wire(LOW)]], trace([0, 2], [MID, LOW], (0, 0, 1)), dict(extra="active")
    yield "interrupted", [[wire(MID)], [coder, wire(HIGH)]], trace([0, 2], [MID, HIGH], (1, 0, 0)), dict(extra="interrupted")
    yield "orphan", [[wire(LOW)], [wire(HIGH)]], trace([0], [LOW]), dict(extra="orphan")
    yield "duplicate-directory", [[wire(MID)], [wire(LOW)]], trace([0, 1], [MID, LOW], (0, 0, 1)), dict(duplicate=True)
    yield "manifest-order", [[wire(MID)], [wire(LOW)]], trace([0, 1], [LOW, MID], (1, 0, 0)), dict(reverse=True)
    for problem in ("missing", "unreadable", "absent-array", "non-array", "bad-row"):
        yield problem, [[wire(LOW)], [coder], [wire(HIGH)]], None, dict(damage=problem)


def write(root, rounds, *, report=None, stale_report=False, extra=None,
          duplicate=False, reverse=False, damage=None):
    def store(name, body):
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(body), encoding="utf-8")

    rows = []
    for i, requests in enumerate(rounds, 1):
        directory = f"iteration-{i:02}"
        task = f"task-{i}"
        work = dict(task_id=task, root="sample", request_limit=32, assists=[],
                    requests=[dict(r, id=j) for j, r in enumerate(requests)])
        rows.append(dict(iteration=i, directory=directory, task_id=task,
                         termination="budget_exhausted", completed=False, progress={},
                         task_requests=sum(r.get("charge", "task") == "task" for r in requests),
                         wire_requests=len(requests)))
        ledger = f"{directory}/state/tui-work.json"
        if damage and i == 2:
            if damage == "missing":
                continue
            if damage == "unreadable":
                store(ledger, work)
                (root / ledger).write_bytes(b"{")
                store(f"{directory}/report.json", dict(work=work))
                continue
            if damage == "absent-array":
                del work["requests"]
            if damage == "non-array":
                work["requests"] = {}
            if damage == "bad-row":
                work["requests"] = [None]
        if report == i:
            store(f"{directory}/report.json", dict(version=1, work=work))
        else:
            store(ledger, work)
        if stale_report:
            alt = dict(work, requests=[dict(wire(HIGH), id=0)])
            store(f"{directory}/report.json", dict(version=1, work=alt))

    manifest = dict(version=1, iterations=rows, completed=False, stop_reason="iteration_limit")
    if extra:
        last = rows.pop()
        if extra == "active":
            manifest["active_iteration"] = last["directory"]
        if extra == "interrupted":
            manifest["interrupted_iteration"] = last
    if duplicate:
        rows.insert(1, dict(rows[0]))
    if reverse:
        rows.reverse()
    recorded = rows + ([manifest["interrupted_iteration"]] if extra == "interrupted" else [])
    for field in ("task_requests", "wire_requests"):
        manifest[field] = sum(r[field] for r in recorded)
    store("iterations.json", manifest)


def snapshot(root):
    return {str(p.relative_to(root)): (
        p.lstat().st_mode, p.lstat().st_mtime_ns,
        hashlib.sha256(p.read_bytes()).hexdigest() if p.is_file() and not p.is_symlink() else None,
    ) for p in (root, *root.rglob("*"))}


def unique(pairs):
    if len(dict(pairs)) != len(pairs):
        raise ValueError("duplicate key")
    return dict(pairs)


def run(binary, root):
    env = {"PATH": os.defpath, "SPIRAL_CODER_NO_DOTENV": "1", "HOME": str(root)}
    if "SystemRoot" in os.environ:
        env["SystemRoot"] = os.environ["SystemRoot"]
    result = subprocess.run([binary, "coupled-status", "--run-dir", root], cwd=root,
                            env=env, capture_output=True, timeout=15, check=True)
    data = json.loads(result.stdout, object_pairs_hook=unique)
    if not isinstance(data, dict):
        raise ValueError("status is not an object")
    return data


def same(left, right):
    return json.dumps(left, sort_keys=True, allow_nan=False) == json.dumps(right, sort_keys=True, allow_nan=False)


def paired_inputs(root, interruption):
    """Normalize exactly one known field before comparing every serialized input."""
    assets = {str(p.relative_to(root)): json.loads(p.read_bytes(), object_pairs_hook=unique)
              for p in root.rglob("*") if p.is_file()}
    row = assets["iteration-01/state/tui-work.json"]["requests"][1]
    if row["stream_interruption"] != interruption:
        raise ValueError("unexpected interruption in paired control")
    row["stream_interruption"] = None
    return assets


def assess(baseline, candidate, guide):
    records = []
    pair = {}
    for name, rounds, expected, options in scenarios():
        with tempfile.TemporaryDirectory() as path:
            root = Path(path).resolve()
            write(root, rounds, **options)
            if name in ("one-field-clean", "one-field-interrupted"):
                pair[name] = paired_inputs(root, None if name == "one-field-clean" else "read_failed")
            before = snapshot(root)
            previous = run(baseline, root)
            if "observer_cues" in previous or snapshot(root) != before:
                raise RuntimeError("expected an unmodified, read-only baseline")
            try:
                current = run(candidate, root)
                present = "observer_cues" in current
                actual = current.pop("observer_cues", None)
                record = dict(projection=present and same(actual, expected),
                              existing_status=same(current, previous))
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                record = dict(projection=False, existing_status=False, error=type(error).__name__)
            record["read_only"] = before == snapshot(root)
            records.append(dict(name=name, passed=all(value is True for value in record.values()), **record))
    if not same(pair["one-field-clean"], pair["one-field-interrupted"]):
        raise ValueError("paired fixtures differ outside the selected receipt field")
    example = False
    if guide:
        for payload in re.findall(r"^ *\x60{3}json[ \t]*\r?\n(.*?)^ *\x60{3}[ \t]*\r?$",
                                  guide.read_text(encoding="utf-8"), re.M | re.S):
            try:
                obj = json.loads(payload, object_pairs_hook=unique)
                if isinstance(obj, dict) and same(obj.get("observer_cues"), VISIBLE):
                    example = True
            except ValueError:
                continue
    return dict(cases=records, passed=sum(row["passed"] for row in records),
                total=len(records), guide_example=example if guide else None)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--guide", type=Path)
    args = parser.parse_args()
    result = assess(args.baseline.resolve(), args.candidate.resolve(), args.guide)
    print(json.dumps(result, indent=2))
    raise SystemExit(int(result["passed"] != result["total"] or result["guide_example"] is False))
