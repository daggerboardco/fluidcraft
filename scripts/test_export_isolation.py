"""Per-call exporter staging must never consume leftovers or cross-talk."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

BINARY = os.environ.get("FLUIDCRAFT_TEST_BINARY")
STL = "solid p\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid p\n"


@unittest.skipUnless(BINARY, "requires built CLI")
class ExportIsolationTests(unittest.TestCase):
    def test_no_output_never_consumes_stale_file(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            source = root / "input.step"
            source.touch()
            output = root / "out.stl"
            output.write_text("preserved")
            stale = root / "out.solidcraft-tmp.stl"
            stale.write_text(STL)
            tool = root / "noop"
            tool.write_text("#!/bin/sh\nexit 0\n")
            tool.chmod(0o755)
            result = subprocess.run([BINARY, "geometry", "convert", str(source), "--out", str(output), "--solidcraft", str(tool)], capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(output.read_text(), "preserved")
            self.assertEqual(stale.read_text(), STL)

    def test_concurrent_exports_have_distinct_staging(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            source = root / "input.step"
            source.touch()
            (root / "fixture").write_text(STL)
            tool = root / "exporter"
            tool.write_text('#!/bin/sh\nprintf "%s\\n" "$4" >> "$(dirname "$0")/paths"\nsleep 0.1\ncp "$(dirname "$0")/fixture" "$4"\n')
            tool.chmod(0o755)
            # Same stem, different suffixes previously shared one temporary file.
            outputs = [root / "out.stl", root / "out.mesh"]
            jobs = [subprocess.Popen([BINARY, "geometry", "convert", str(source), "--out", str(p), "--solidcraft", str(tool)], stdout=subprocess.PIPE, stderr=subprocess.PIPE) for p in outputs]
            for job in jobs:
                _, err = job.communicate(timeout=10)
                self.assertEqual(job.returncode, 0, err)
            paths = (root / "paths").read_text().splitlines()
            self.assertEqual(len(set(paths)), 2)
            for path in paths:
                self.assertFalse(Path(path).exists())
                self.assertFalse(Path(path).parent.exists())
            for output in outputs:
                self.assertIn("vertex", output.read_text())
