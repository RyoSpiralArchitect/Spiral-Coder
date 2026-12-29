"""Check the real source archive against its checkout, without publishing."""
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]

# Cargo leaves nested crates out of the parent package. Keep only the four
# inputs used by the parent's tests and check them against the live fixtures.
NESTED_INPUTS = {
    "observer-rules.md": "runtime-self-fix-observer-rules/.spiral-coder.md",
    "pr-ready.md": "runtime-self-fix-pr-ready/.spiral-coder.md",
    "greet.toml": "runtime-resume-damaged-exchange/Cargo.toml",
    "greet.rs": "runtime-resume-damaged-exchange/src/lib.rs",
}


@unittest.skipUnless((ROOT / ".git").exists() and shutil.which("cargo"), "requires a Cargo checkout")
class CargoPackageTests(unittest.TestCase):
    def test_archive_has_test_inputs_and_readme_image_without_the_eval_archive(self):
        with tempfile.TemporaryDirectory() as target:
            # Inspect the payload without resolving dependencies. A regular
            # release package still ships Cargo.lock and gets built separately.
            result = subprocess.run(
                ["cargo", "package", "--locked", "--offline", "--allow-dirty",
                 "--exclude-lockfile", "--no-verify", "--target-dir", target],
                cwd=ROOT, capture_output=True, text=True, timeout=60,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            (package,) = (Path(target) / "package").glob("*.crate")
            with tarfile.open(package, "r:gz") as archive:
                files = {
                    member.name.split("/", 1)[1]: member
                    for member in archive if member.isfile()
                }
                self.assertEqual(
                    {
                        p for p in files
                        if p.startswith(("docs/evals/", "docs/screenshots/"))
                        or (p.startswith("docs/") and p.count("/") == 1 and p.endswith(".png"))
                    },
                    {
                        "docs/evals/2026-10-29-observer-closeout/interruption-r8.json",
                        "docs/evals/2026-11-11-coupled-status/s5-checklist/plan-format-rejection.json",
                        "docs/screenshots/spiral-coder-overview.png",
                    },
                )
                for name, original in NESTED_INPUTS.items():
                    with self.subTest(name=name):
                        member = files[f"tests/fixtures/packaged/{name}"]
                        with archive.extractfile(member) as packed:
                            expected = (ROOT / "tests/fixtures" / original).read_bytes()
                            self.assertEqual(packed.read(), expected)
