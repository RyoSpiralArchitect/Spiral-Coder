import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


HELPER = Path(__file__).resolve().parents[1] / 'src' / 'fixture_input_probe.py'
SOURCE = """import json, os, subprocess, tempfile, unittest
from pathlib import Path
class Sample(unittest.TestCase):
    def test_total(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'set.json').write_text(json.dumps({'rows':[{'id':1}, {'id':2}]}))
            result = subprocess.run([os.environ['DEMO_BIN'], str(root)], capture_output=True, text=True)
            self.assertEqual(json.loads(result.stdout), {'total':3}, 'sample=active')
"""


@unittest.skipUnless(os.name == 'posix', 'test executable uses a shebang')
class FixtureInputProbe(unittest.TestCase):
    def invoke(self, implementation, source=SOURCE, sha=None):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            (root / 'check_input.py').write_text(source)
            binary = root / 'target' / 'app'
            binary.parent.mkdir()
            binary.write_text('#!' + sys.executable + ' -BS\nimport sys,json\nfrom pathlib import Path\n' + implementation)
            binary.chmod(0o700)
            line = next(i for i, s in enumerate(source.splitlines(), 1) if 'self.assertEqual' in s)
            run = subprocess.run([sys.executable, '-BS', '-c', HELPER.read_text(), 'check_input.Sample.test_total',
                                  str(line), 'sample=active', 'result', sha or hashlib.sha256(source.encode()).hexdigest(),
                                  'total=2'], cwd=root, env={**os.environ, 'DEMO_BIN':str(binary),
                                  'CARGO_TARGET_DIR':str(binary.parent)},
                                 text=True, capture_output=True, check=False)
            self.assertEqual((root / 'check_input.py').read_text(), source)
            return run

    def test_actual_cli_responses_distinguish_row_count_and_stored_total(self):
        for body, expected in [("print(json.dumps({'total':len(json.loads((Path(sys.argv[1])/'set.json').read_text())['rows'])}))", 1),
                               ("print(json.dumps({'total':2}))", 2)]:
            with self.subTest(expected=expected):
                r = self.invoke(body)
                self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
                data = json.loads(r.stdout.split('Fixture input probe: ')[1])
                self.assertEqual((data['control'],data['variant']), ({'total':2}, {'total':expected}))
                self.assertEqual((data['file'],data['array'],data['removed_index']), ('set.json','rows',1))

    def test_changes_elsewhere_in_public_output_are_measured_at_an_exact_pointer(self):
        r = self.invoke("count = len(json.loads((Path(sys.argv[1])/'set.json').read_text())['rows'])\n"
                        "print(json.dumps({'total':2,'detail/~x':{'rows':count,'stable':8}}))")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        data = json.loads(r.stdout.split('Fixture input probe: ')[1])
        self.assertEqual(data['control'], data['variant'])
        self.assertEqual(data['other_changed_integers'], [{'pointer':'/detail~1~0x/rows','control':2,'variant':1}])
        self.assertFalse(data['additional_changes_clipped'])

    def test_directory_changes_make_the_control_or_variant_inconclusive(self):
        source = SOURCE.replace("            result =", "            (root / 'empty.json').mkdir()\n            result =")
        for count, modify, why in [(2, "(root/'marker').mkdir()", 'unchanged input'),
                                   (1, "(root/'empty.json').rmdir()", 'modified the variant')]:
            with self.subTest(count=count):
                body = ("root = Path(sys.argv[1])\n"
                        "rows = json.loads((root / 'set.json').read_text())['rows']\n"
                        f"if root.name == 'input' and len(rows) == {count}: {modify}\n"
                        "print(json.dumps({'total':2}))")
                run = self.invoke(body, source=source)
                self.assertNotEqual(run.returncode, 0)
                self.assertIn(why, run.stdout)

    def test_fixture_reference_names_the_input_pointer_and_only_its_literal_directory(self):
        source = SOURCE.replace("            (root / 'set.json')", """            (root / 'batch').mkdir()
            (root / 'index.json').write_text(json.dumps({'route/key': 'batch', 'other': 'unrelated'}))
            (root / 'batch' / 'set.json')""")
        run = self.invoke("print(json.dumps({'total':2}))", source=source)
        self.assertEqual(run.returncode, 0, run.stdout)
        result = json.loads(run.stdout.split('Fixture input probe: ', 1)[1])
        self.assertEqual(result['directory_references'],
                         [{'file':'index.json','pointer':'/route~1key','directory':'batch'}])
        self.assertEqual(result['control'], result['variant'])

    def test_changed_source_ambiguous_inputs_and_wrong_control_are_inconclusive(self):
        for changes, reason in [
            ({'sha':'0'*64}, 'source changed'),
            ({'source':SOURCE.replace("'rows':[", "'more':[{}], 'rows':[")}, 'one record array'),
            ({'source':SOURCE.replace('            result =', "            (root / 'alias').symlink_to('set.json')\n            result =")}, 'tree unsupported'),
            ({'implementation':"print(json.dumps({'total':4}))"}, 'disagrees'),
            ({'source':SOURCE.replace("{'total':3}", "{'total':2}")}, 'did not yield'),
        ]:
            with self.subTest(reason=reason):
                r = self.invoke(**{'implementation':"print(json.dumps({'total':2}))", **changes})
                self.assertNotEqual(r.returncode, 0)
                self.assertIn(reason, r.stdout)
