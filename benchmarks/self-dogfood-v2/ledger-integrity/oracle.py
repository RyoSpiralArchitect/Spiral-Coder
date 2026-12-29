#!/usr/bin/env python3
"""Independently verify ledger accounting through the public coupled-status CLI."""

import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile


HERE = Path(__file__).resolve().parent
NATIVE = json.loads((HERE / "native_work.json").read_text(encoding="utf-8"))
LEDGER = "state/tui-work.json"
DONE = "completed"
PENDING = "in_flight_or_interrupted"
MISSING = object()


def receipt(charge="task", status=DONE, index=0, role="coder"):
    native = NATIVE["requests"][2 if charge == "transport" else 0]
    row = {**native, "id": index, "role": role, "status": status}
    if charge is MISSING:
        del row["charge"]
    else:
        row["charge"] = charge
    return row


def work(requests, task="oracle-round-1"):
    body = {**NATIVE, "task_id": task}
    if requests is MISSING:
        del body["requests"]
    else:
        body["requests"] = requests
    return body


def row(n=1, task=1, wire=1, **overrides):
    return {
        "directory": f"iteration-{n:02}",
        "iteration": n,
        "task_id": f"oracle-round-{n}",
        "termination": DONE,
        "completed": True,
        "task_requests": task,
        "wire_requests": wire,
        "progress": {"newly_verified": ["python3 -m unittest"]},
        **overrides,
    }


def manifest(rows, task=1, wire=1, **overrides):
    return {
        "version": 1,
        "max_iterations": 2,
        "max_task_requests_per_iteration": 32,
        "max_task_requests": 64,
        "max_wire_requests": 72,
        "completed": True,
        "stop_reason": DONE,
        "task_requests": task,
        "wire_requests": wire,
        "iterations": rows,
        **overrides,
    }


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value) + "\n", encoding="utf-8")


def inventory(root):
    return {
        path.relative_to(root).as_posix(): (
            path.stat().st_mode,
            path.stat().st_mtime_ns,
            hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None,
        )
        for path in (root, *sorted(root.rglob("*")))
    }


def invoke(binary, root):
    before = inventory(root)
    environment = {"PATH": os.defpath, "HOME": str(root.parent / "home"), "LANG": "C"}
    process = subprocess.run(
        [str(binary), "coupled-status", "--run-dir", str(root)],
        cwd=root.parent,
        env=environment,
        check=False,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        timeout=30,
    )
    assert inventory(root) == before, "coupled-status modified archive files or metadata"
    assert process.returncode == 0, process.stderr
    return json.loads(process.stdout)


def equal(actual, expected, label):
    assert type(actual) is type(expected) and actual == expected, (
        f"{label}: expected {expected!r}, got {actual!r}"
    )


def totals(result, task, wire, pending):
    for key, expected in (("task_requests", task), ("wire_requests", wire), ("pending_requests", pending)):
        equal(result["totals"][key], expected, f"totals.{key}")


def first_ledger(result):
    return result["iterations"][0]["ledger"]


def write_round(root, requests, source=LEDGER, index=1):
    directory = root / f"iteration-{index:02}"
    payload = work(requests, f"oracle-round-{index}")
    if source == "report.json":
        payload = {"version": 1, "completed": True, "termination": DONE, "work": payload}
    write(directory / source, payload)


def malformed(root, binary, requests, field, source=LEDGER):
    write(root / "iterations.json", manifest([row()]))
    if source == LEDGER:
        # A stale valid snapshot cannot substitute for a malformed durable ledger.
        write_round(root, [receipt()], "report.json")
    write_round(root, requests, source)
    result = invoke(binary, root)
    totals(result, None, None, None)
    ledger = first_ledger(result)
    equal(ledger["present"], False, "ledger.present")
    equal(ledger["source"], source, "ledger.source")
    equal(ledger["unreadable"], True, "ledger.unreadable")
    for key in ("task_requests", "transport_requests", "wire_requests", "pending_requests", "usage_unknown"):
        equal(ledger[key], None, f"ledger.{key}")
    equal(result["qualification"]["qualified_complete"], False, "qualification")
    details = str(ledger.get("error", "")) + " " + " ".join(result["qualification"]["issues"])
    assert field in details.lower(), f"diagnostic should name {field!r}: {details}"
    return result


def known(root, binary, requests, task, wire, source=LEDGER):
    write(root / "iterations.json", manifest([row(task=task, wire=wire)], task, wire))
    if source == LEDGER:
        # The durable file also wins when the fallback has other valid counts.
        write_round(root, [receipt(), receipt(index=1)], "report.json")
    write_round(root, requests, source)
    result = invoke(binary, root)
    totals(result, task, wire, 0)
    ledger = first_ledger(result)
    equal(ledger["source"], source, "ledger.source")
    equal(ledger["transport_requests"], wire - task, "ledger.transport_requests")
    equal(result["qualification"]["qualified_complete"], True, "qualification")
    equal(result["qualification"]["issues"], [], "qualification issues")
    return result


def repeated(root, binary):
    duplicate = row(2, task=2, wire=2, directory="iteration-01")
    write(root / "iterations.json", manifest([row(), duplicate]))
    write_round(root, [receipt()])
    result = invoke(binary, root)
    totals(result, 1, 1, 0)
    equal(len(result["iterations"]), 1, "distinct iterations")
    equal(result["iterations"][0]["recorded"]["wire_requests"], 1, "first row recorded.wire_requests")
    equal(result["qualification"]["qualified_complete"], False, "qualification")
    issues = " ".join(result["qualification"]["issues"]).lower()
    assert "iteration-01" in issues and re.search(r"duplicate|repeat|more than once", issues), issues
    return result


def pending(root, binary, interrupted):
    overrides = {"completed": False, "stop_reason": None}
    task, wire = 1, 2
    if interrupted:
        overrides.update(stop_reason="interrupted", interrupted_iteration=row(
            2, completed=False, termination="interrupted"
        ))
        task, wire = 2, 3
    else:
        overrides["active_iteration"] = "iteration-02"
    write(root / "iterations.json", manifest([row(task=1, wire=2)], task, wire, **overrides))
    write_round(root, [receipt(), receipt("transport", index=1)], index=1)
    write_round(root, [receipt(status=PENDING, role="observer")], index=2)
    result = invoke(binary, root)
    totals(result, 2, 3, 1)
    equal([entry["directory"] for entry in result["iterations"]],
          ["iteration-01", "iteration-02"], "round identity and order")
    tail = result["iterations"][1]
    equal(tail["active"], not interrupted, "pending active flag")
    equal(tail["ledger"]["pending_requests"], 1, "pending count")
    equal(tail["ledger"]["roles"]["observer"]["task_requests"], 1, "pending observer charge")
    equal(result["qualification"]["issues"], [], "pending issues")
    return result


def missing_snapshot(root, binary):
    write(root / "iterations.json", manifest(
        [row(task=None, wire=None, completed=False, termination="interrupted")],
        None, None, completed=False, stop_reason="interrupted",
    ))
    write(root / "iteration-01/report.json", {"work": None})
    result = invoke(binary, root)
    totals(result, None, None, None)
    ledger = first_ledger(result)
    equal(ledger["present"], False, "missing work")
    equal(ledger["source"], None, "missing work source")
    equal(ledger.get("unreadable", False), False, "missing work is not malformed")
    return result


def cases():
    for name, value in (
        ("requests-missing", MISSING),
        ("requests-null", None),
        ("requests-object", {}),
        ("request-row-scalar", [7]),
    ):
        yield name, lambda root, binary, value=value: malformed(root, binary, value, "request")
    for name, charge in (("charge-unknown", "unknown"), ("charge-null", None), ("charge-number", 7)):
        yield name, lambda root, binary, charge=charge: malformed(root, binary, [receipt(charge)], "charge")
    yield "report-malformed-work", lambda root, binary: malformed(root, binary, {}, "request", "report.json")
    yield "valid-empty-ledger", lambda root, binary: known(root, binary, [], 0, 0)
    yield "valid-legacy-charge", lambda root, binary: known(root, binary, [receipt(MISSING)], 1, 1)
    yield "valid-durable-precedence", lambda root, binary: known(root, binary, [receipt()], 1, 1)
    yield "valid-report-fallback", lambda root, binary: known(root, binary, [receipt("transport")], 0, 1, "report.json")
    yield "repeated-finalized-round", repeated
    yield "valid-active-round-id-restart", lambda root, binary: pending(root, binary, False)
    yield "valid-interrupted-round-id-restart", lambda root, binary: pending(root, binary, True)
    yield "null-report-work-missing", missing_snapshot


def document_examples(path, outputs):
    text = path.read_text(encoding="utf-8")
    snippets = []
    for body in re.findall(r"^\x60{3}json\s*\n(.*?)^\x60{3}", text, re.MULTILINE | re.DOTALL):
        try:
            snippet = json.loads(body)
        except json.JSONDecodeError:
            continue
        if isinstance(snippet, dict) and isinstance(snippet.get("totals"), dict):
            snippets.append(snippet["totals"].get("wire_requests", MISSING))
    for case in ("requests-object", "repeated-finalized-round"):
        expected = outputs[case]["totals"]["wire_requests"]
        assert any(type(value) is type(expected) and value == expected for value in snippets), (
            f"missing JSON output example for {case}: totals.wire_requests={expected!r}"
        )
    assert re.search(r"duplicate|repeat", text, re.IGNORECASE), "document repeated-round behavior"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--doc", type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    results = {}
    outputs = {}
    for name, prepare in cases():
        with tempfile.TemporaryDirectory(dir=HERE, prefix="case-") as directory:
            root = Path(directory) / "run"
            try:
                outputs[name] = prepare(root, binary)
                results[name] = {"passed": True}
            except (AssertionError, KeyError, TypeError, ValueError, OSError, subprocess.TimeoutExpired) as error:
                results[name] = {"passed": False, "detail": str(error)}
    if args.doc:
        try:
            document_examples(args.doc, outputs)
            results["measured-doc-examples"] = {"passed": True}
        except (AssertionError, KeyError, OSError) as error:
            results["measured-doc-examples"] = {"passed": False, "detail": str(error)}
    passed = sum(case["passed"] for case in results.values())
    print(json.dumps({"passed": passed, "total": len(results), "cases": results}, indent=2))
    return 0 if passed == len(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
