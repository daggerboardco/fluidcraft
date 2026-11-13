"""Bounded normalized-facet preflight; not surface topology validation."""
import itertools
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.environ.get("FLUIDCRAFT_TEST_BINARY"), "requires built CLI")
class FacetTests(unittest.TestCase):
    def test_scaled_area_and_output_preservation(self):
        cases = [
            ((0,0,0, 1,0,0, 0,1,0), 1, True),
            ((0,0,0, 1,0,0, 0,1,0), 1e-40, True),
            ((0,0,0, 1e30,0,0, 0,1e30,0), 1, True),
            ((0,0,0, 1,0,0, 1,1e-30,0), 1, True),
            ((0,0,0, 0,0,0, 1,1,1), 1, False),
            ((0,0,0, 1,1,1, 2,2,2), 1, False),
            ((0,0,0, 1,0,0, 0,1e-10,0), 1e-40, False),
        ]
        for huge, tiny in [(2.0**100, 1.0), (2.0**127, 2.0**-149)]:
            for vertices in itertools.permutations([(huge,huge,0), (0,0,0), (tiny,0,0)]):
                cases.append((tuple(x for vertex in vertices for x in vertex), 1, True))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "input.step"
            source.touch()
            fixture = root / "fixture.stl"
            tool = root / "exporter"
            tool.write_text(chr(10).join(['#!/bin/sh', 'cp "$(dirname "$0")/fixture.stl" "$4"', '']))
            tool.chmod(0o755)
            for coords, scale, accepted in cases:
                for binary in [False, True]:
                    with self.subTest(coords=coords, scale=scale, binary=binary):
                        if binary:
                            data = bytes(80) + struct.pack('<I12fH', 1, 0,0,1, *coords, 0)
                        else:
                            lines = ['solid p','facet normal 0 0 1','outer loop']
                            lines += ['vertex ' + ' '.join(map(str,coords[i:i+3])) for i in [0,3,6]]
                            data = chr(10).join(lines+['endloop','endfacet','endsolid p']).encode()
                        fixture.write_bytes(data)
                        for existing in [True, False]:
                            output = root / 'output.stl'
                            if existing:
                                output.write_text('sentinel')
                            elif output.exists():
                                output.unlink()
                            result = subprocess.run([os.environ['FLUIDCRAFT_TEST_BINARY'], 'geometry','convert',str(source),'--out',str(output),'--solidcraft',str(tool),'--scale',str(scale)],capture_output=True)
                            self.assertEqual(result.returncode == 0, accepted, result.stderr)
                            if not accepted:
                                self.assertIn(b'zero-area facet',result.stderr)
                                if existing:
                                    self.assertEqual(output.read_text(),'sentinel')
                                else:
                                    self.assertFalse(output.exists())
