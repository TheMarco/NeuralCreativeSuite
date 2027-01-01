"""Regression checks for packaging the complete offline manual collection."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import suite_guides

ROOT = Path(__file__).resolve().parents[1]


class Manuals(unittest.TestCase):
    def test_rebuild_replaces_only_a_complete_export(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "source"
            resources = Path(folder) / "Resources"
            resources.mkdir()
            suite_guides.stage(resources, None)
            for page in suite_guides.PAGES:
                path = source / page
                path.parent.mkdir(exist_ok=True, parents=True)
                path.write_text(page)
            shutil.copyfile(ROOT / "licenses/help" / suite_guides.TERMS,
                            source / "assets" / suite_guides.TERMS)
            stale = source / "old.html"
            stale.write_text("old")
            suite_guides.stage(resources, source)
            env = {**os.environ, "NEURAL_SUITE_GUIDES": "source"}
            path = subprocess.check_output([sys.executable, ROOT / "scripts/suite_guides.py"],
                                           cwd=folder, env=env, text=True).strip()
            self.assertEqual(path, str(source.resolve()))
            with self.assertRaisesRegex(SystemExit, "refresh the existing manuals"):
                suite_guides.preflight(resources, None)
            old = resources / "SuiteGuides" / stale.name
            stale.unlink()
            audio = source / "guides/audio/manual/index.html"
            audio.unlink()
            with self.assertRaisesRegex(SystemExit, "guides/audio"):
                suite_guides.stage(resources, source)
            self.assertEqual(old.read_text(), "old")
            audio.write_text("new")
            suite_guides.stage(resources, source)
            self.assertFalse(old.exists())
            self.assertEqual((resources / "SuiteGuides" / audio.relative_to(source)).read_text(), "new")
            stale.symlink_to(audio)
            with self.assertRaisesRegex(SystemExit, "symbolic links"):
                suite_guides.stage(resources, source)

    @unittest.skipUnless(sys.platform == "darwin", "Mac installer entry points")
    def test_missing_manuals_stop_both_full_builds(self):
        env = {k: v for k, v in os.environ.items() if k != "NEURAL_SUITE_GUIDES"}
        with tempfile.TemporaryDirectory() as root:
            args = [
                ["bash", "scripts/suite-macos.sh", root, root, root, root],
                [sys.executable, "scripts/package-installers-macos.py", "--hub", root,
                 "--editors", root, "--output", str(Path(root) / "Installers")],
            ]
            for command in args:
                check = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, text=True)
                self.assertNotEqual(check.returncode, 0)
                self.assertIn("NEURAL_SUITE_GUIDES", check.stderr)


if __name__ == "__main__":
    unittest.main()
