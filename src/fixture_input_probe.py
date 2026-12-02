"""Run a one-record diagnostic on disposable inputs made by the failing unittest."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


class Unavailable(ValueError):
    pass


def leaves(value, key=None):
    if isinstance(value, dict):
        for name, child in value.items():
            yield from leaves(child, name)
    elif isinstance(value, list):
        for child in value:
            yield from leaves(child)
    else:
        yield key, value


def measured(output, fields):
    result = {}
    for name, value in leaves(output):
        if name in fields:
            if name in result or type(value) is not int:
                raise Unavailable('public field is ambiguous or nonnumeric')
            result[name] = value
    if result.keys() != fields.keys():
        raise Unavailable('public fields missing')
    return result


def json_pointer(path):
    return '/' + '/'.join(key.replace('~', '~0').replace('/', '~1') for key in path)


def other_integer_changes(control, variant, fields):
    """Report changed public values at the same JSON pointer on both sides."""
    def compare_values(before, after, path=(), field=None):
        if len(path) > 16:
            return
        if type(before) is int and type(after) is int:
            if (before != after and field not in fields
                    and max(before.bit_length(), after.bit_length()) <= 64):
                pointer = json_pointer(path)
                if len(pointer) <= 240:
                    yield {'pointer': pointer, 'control': before, 'variant': after}
        elif isinstance(before, dict) and isinstance(after, dict):
            for key in sorted(before.keys() & after.keys()):
                yield from compare_values(before[key], after[key], (*path, key), key)
        elif isinstance(before, list) and isinstance(after, list) and len(before) == len(after):
            for i, (left, right) in enumerate(zip(before, after)):
                yield from compare_values(left, right, (*path, str(i)))
    changes = []
    for item in compare_values(control, variant):
        if len(changes) == 8:
            return changes, True
        changes.append(item)
    return changes, False


def inputs(root):
    entries = {}
    size = count = 0
    for directory, dirs, names in os.walk(root, followlinks=False, onerror=walk_error):
        for name in dirs + names:
            path = Path(directory, name)
            mode = path.lstat()
            count += 1
            if count > 128 or not (stat.S_ISDIR(mode.st_mode) or stat.S_ISREG(mode.st_mode)):
                raise Unavailable('fixture tree unsupported')
            if stat.S_ISREG(mode.st_mode):
                size += mode.st_size
                if mode.st_nlink != 1 or size > 2 * 1024 * 1024:
                    raise Unavailable('fixture is linked or exceeds size bound')
                entries[path.relative_to(root)] = path.read_bytes()
            else:
                entries[path.relative_to(root)] = None
    return entries


def walk_error(exc):
    raise exc


def record_array(files, output):
    directories = {v for _, v in leaves(output) if isinstance(v, str)}
    candidates = []
    for rel, raw in files.items():
        if raw is None or rel.suffix != '.json':
            continue
        doc = json.loads(raw)
        if isinstance(doc, dict):
            for key, value in doc.items():
                if isinstance(value, list) and value and all(isinstance(row, dict) for row in value):
                    named = any(p.as_posix() in directories for p in rel.parents if p != Path('.'))
                    candidates.append((named, rel, key))
    choices = [c for c in candidates if c[0]] or candidates
    if len(choices) != 1:
        raise Unavailable('could not identify one record array from the public output')
    return choices[0][1:]


def directory_references(files, varied_file):
    """Sample literal references to the varied file's parent directories on the control."""
    def display_path(path):
        return (len(path.encode()) <= 240 and path.isprintable()
                and '\\' not in path and not Path(path).is_absolute())
    parents = {p.as_posix() for p in varied_file.parents if p != Path('.') and display_path(p.as_posix())}
    if not parents:
        return []

    def matches(value, path):
        if len(path) > 12:
            return
        if isinstance(value, str) and path and value in parents:
            pointer = json_pointer(path)
            if len(pointer) <= 240 and pointer.isprintable():
                yield pointer, value
        elif isinstance(value, dict):
            for key, item in value.items():
                yield from matches(item, (*path, key))
        elif isinstance(value, list):
            for index, item in enumerate(value):
                yield from matches(item, (*path, str(index)))

    found = []
    for rel in sorted(files):
        if rel == varied_file or rel.suffix != '.json' or files[rel] is None or not display_path(rel.as_posix()):
            continue
        for pointer, directory in matches(json.loads(files[rel]), ()):
            found.append({'file':rel.as_posix(), 'pointer':pointer, 'directory':directory})
            if len(found) == 4:
                return found
    return found


def compare(argv, root, original, fields, scratch, run):
    frozen = inputs(root)
    relative, key = record_array(frozen, original)
    # Use the same pathname for both executions to hold all CLI arguments fixed.
    copy = scratch / 'input'
    shutil.copytree(root, copy)
    copied = inputs(copy)
    if frozen != copied:
        raise Unavailable('copied fixture differs')
    # Serialize the chosen file identically on both sides. Whitespace in the
    # original file must not be a second variable in the measured pair.
    path = copy / relative
    document = json.loads(copied[relative])
    path.write_bytes(json.dumps(document).encode())
    copied = inputs(copy)
    def invoke():
        call = run([*argv[:-1], str(copy)], capture_output=True, timeout=20)
        if call.returncode or len(call.stdout) > 512 * 1024:
            raise Unavailable('fixture command failed or exceeded output bound')
        return json.loads(call.stdout)
    control = invoke()
    if json.dumps(control, sort_keys=True) != json.dumps(original, sort_keys=True) or inputs(copy) != copied:
        raise Unavailable('unchanged input did not reproduce the original public output')
    count = len(document[key])
    document[key].pop()
    path.write_bytes(json.dumps(document).encode())
    changed = inputs(copy)
    if set(changed) != set(copied) or [p for p in changed if changed[p] != copied[p]] != [relative]:
        raise Unavailable('variation was not confined to one fixture file')
    variant = invoke()
    if inputs(copy) != changed:
        raise Unavailable('command modified the variant')
    others, more = other_integer_changes(control, variant, fields)
    result = {'file':relative.as_posix(), 'array':key, 'removed_index':count-1,
            'records_before':count, 'records_after':count-1,
            'control':measured(control, fields), 'variant':measured(variant, fields),
            'other_changed_integers':others, 'additional_changes_clipped':more}
    references = directory_references(frozen, relative)
    if references and len(json.dumps({**result, 'directory_references':references})) <= 12_288:
        result['directory_references'] = references
    return result


def execute(method, line, label, local, source_hash, fields):
    file = Path(*method.split('.')[:-2]).with_suffix('.py').resolve()
    if hashlib.sha256(file.read_bytes()).hexdigest() != source_hash:
        raise Unavailable('test source changed since its native read')
    roots = set()
    original_run = subprocess.run
    original_assert = unittest.TestCase.assertEqual
    temp = tempfile.TemporaryDirectory
    result = {}
    latest = None
    problems = []
    class TrackedTemp(temp):
        def __enter__(self):
            root = super().__enter__()
            roots.add(Path(root).absolute())
            return root
        def __exit__(self, *args):
            roots.discard(Path(self.name).absolute())
            return super().__exit__(*args)
    def observe(*args, **kwargs):
        nonlocal latest
        process = original_run(*args, **kwargs)
        latest = None
        if (len(args) == 1 and isinstance(args[0], (list, tuple))
                and kwargs.get('capture_output') is True and kwargs.get('text') is True
                and set(kwargs) <= {'capture_output', 'text', 'check'} and process.returncode == 0):
            latest = (process, tuple(map(os.fspath, args[0])), Path.cwd())
        return process
    def assertion(self, a, b, msg=None):
        frame = sys._getframe(1)
        if not (self.id() == method and frame.f_lineno == line
                and Path(frame.f_code.co_filename).resolve() == file and isinstance(msg, str)
                and re.split('[;, ]', msg, maxsplit=1)[0] == label):
            return original_assert(self, a, b, msg)
        try:
            return original_assert(self, a, b, msg)
        except AssertionError:
            pass
        try:

            if result or latest is None or frame.f_locals.get(local) is not latest[0]:
                raise Unavailable('no unique source-bound subprocess result')
            process, argv, cwd = latest
            if (not 2 <= len(argv) <= 12 or cwd != workspace or not Path(argv[0]).is_absolute()
                    or not all(re.fullmatch('[A-Za-z0-9_-]+', v) for v in argv[1:-1])):
                raise Unavailable('unsupported invocation')
            program = Path(argv[0]).resolve(strict=True)
            build = Path(os.environ.get('CARGO_TARGET_DIR') or workspace / 'target').resolve()
            if not (build != Path(build.anchor) and build in program.parents and program.is_file()):
                raise Unavailable('command is not the local build output')
            root = Path(argv[-1])
            if (not root.is_absolute() or '..' in root.parts or not root.is_dir()
                    or not any((p in root.parents or p == root)
                               and root.resolve() == p.resolve() / root.relative_to(p) for p in roots)):
                raise Unavailable('directory is not an active temporary fixture')
            if len(process.stdout) > 512 * 1024:
                raise Unavailable('original output exceeds size bound')
            output = json.loads(process.stdout)
            if measured(output, fields) != fields:
                raise Unavailable('current control disagrees with the preceding measurement')
            with temp() as scratch:
                result.update(compare(argv, root, output, fields, Path(scratch), original_run))
        except (Unavailable, OSError, ValueError, subprocess.SubprocessError) as problem:
            problems.append(str(problem))
        return original_assert(self, a, b, msg)
    workspace = Path.cwd()
    # Load the test while the standard-library observation hooks are installed.
    with patch.object(tempfile, 'TemporaryDirectory', TrackedTemp), patch.object(subprocess, 'run', observe), patch.object(unittest.TestCase, 'assertEqual', assertion):
        suite = unittest.defaultTestLoader.loadTestsFromName(method)
        log = io.StringIO()
        with contextlib.redirect_stdout(log), contextlib.redirect_stderr(log):
            verdict = unittest.TextTestRunner(stream=log, buffer=True).run(suite)
    if problems:
        raise Unavailable(problems[0])
    if verdict.testsRun != 1 or len(verdict.failures) != 1 or verdict.errors or not result:
        raise Unavailable('labelled failing assertion did not yield a complete comparison')
    return result


if __name__ == '__main__':
    method, line, label, local, source_hash, *pairs = sys.argv[1:]
    fields = {name:int(value) for name, value in (p.split('=', 1) for p in pairs)}
    try:
        measured_pair = execute(method, int(line), label, local, source_hash, fields)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as problem:
        print('Fixture input probe inconclusive:', str(problem)[:180])
        sys.exit(1)
    print('Fixture input probe:', json.dumps(measured_pair, sort_keys=True))
