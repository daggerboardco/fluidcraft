"""Case generation must not embed arbitrary filenames as dictionary syntax."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

BINARY = os.environ.get("FLUIDCRAFT_TEST_BINARY")


@unittest.skipUnless(BINARY, "requires built CLI")
class SurfaceNameTests(unittest.TestCase):
    def test_surface_name_mapping_is_consistent(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            tool = root / "exporter"
            tool.write_text('''#!/bin/sh
cat > "$4" <<EOF
solid p
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex 1 0 0
vertex 0 1 0
endloop
endfacet
endsolid p
EOF
''')
            tool.chmod(0o755)
            names = ["washer", "Part_02", "pump housing", "inlet", "outlet", "lowerWall", "upperWall", "sideWalls", "xMin", "zMax", "1part", "a.b", 'quote"part', "a;part", "café", "part-name"]
            for index, name in enumerate(names):
                with self.subTest(name=name):
                    source = root / (name + ".step")
                    source.touch()
                    case = root / str(index)
                    expected = name if index < 2 else "importedSurface"
                    p = subprocess.run([BINARY, "new", str(case), "--geometry", str(source), "--solidcraft", str(tool), "--layers"], capture_output=True)
                    self.assertEqual(p.returncode, 0, p.stderr)
                    self.assertTrue((case / "constant/geometry" / (expected + ".stl")).is_file())
                    snappy = (case / "system/snappyHexMeshDict").read_text()
                    self.assertIn('file "' + expected + '.stl";', snappy)
                    for field in ["U", "p", "nut", "nuTilda"]:
                        text = (case / "0" / field).read_text()
                        self.assertEqual(text.count(expected + chr(10)), 1)
                    if name != expected and name not in ["inlet", "outlet", "lowerWall", "upperWall", "sideWalls", "xMin", "zMax"]:
                        self.assertNotIn(name, snappy)
