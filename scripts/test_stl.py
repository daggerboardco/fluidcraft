"""Exercise STL syntax through the real conversion command with a fake exporter."""
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.environ.get("FLUIDCRAFT_TEST_BINARY"), "requires built CLI")
class StlTests(unittest.TestCase):
    def test_format_contract(self):
        good = b"solid part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid part\n"
        binary = b"solid facet arbitrary header".ljust(80, b" ") + struct.pack("<I12fH", 1, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0)
        valid = [good, binary, good.replace(b"part", b"a long solid name"), good.replace(b"\n", b"\r\n")]
        invalid = [good.replace(b"endfacet\n", b""), good.replace(b"endloop\n", b""), good.replace(b"outer loop", b"garbage"), good.replace(b"endloop", b"vertex 1 1 1\nendloop"), good.replace(b"endsolid part\n", b""), good + b"garbage", b"solid empty\nendsolid empty\n", binary[:-1], binary + b"x", bytes(84)]
        valid += [good.replace(b"endsolid part", b"endsolid"), good.replace(b"facet normal", b"\nfacet normal"), good.replace(b"endsolid part", good.split(b"\n", 1)[1])]
        for keyword in [b"normal", b"outer", b"loop", b"vertex", b"endloop", b"endfacet"]:
            invalid.append(good.replace(keyword, b"wrong", 1))
        invalid += [good.replace(b"vertex 0 1 0\n", b""), good.replace(b"vertex 0 1 0", b"vertex 0 1"), good + good]
        for count in [0, 2, 4294967295]:
            invalid.append(binary[:80] + struct.pack("<I", count) + binary[84:])
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "input.step"
            source.touch()
            fixture = root / "fixture.stl"
            tool = root / "exporter"
            tool.write_text('#!/bin/sh\ncp "$(dirname "$0")/fixture.stl" "$4"\n')
            tool.chmod(0o755)
            output = root / "output.stl"
            for data, accepted in [(x, True) for x in valid] + [(x, False) for x in invalid]:
                with self.subTest(data=data[:40], accepted=accepted):
                    fixture.write_bytes(data)
                    output.write_text("preserved")
                    result = subprocess.run([os.environ["FLUIDCRAFT_TEST_BINARY"], "geometry", "convert", str(source), "--out", str(output), "--solidcraft", str(tool)], capture_output=True)
                    self.assertEqual(result.returncode == 0, accepted, result.stderr)
                    if not accepted:
                        self.assertEqual(output.read_text(), "preserved")
                        output.unlink()
                        result = subprocess.run([os.environ["FLUIDCRAFT_TEST_BINARY"], "geometry", "convert", str(source), "--out", str(output), "--solidcraft", str(tool)], capture_output=True)
                        self.assertNotEqual(result.returncode, 0)
                        self.assertFalse(output.exists())
