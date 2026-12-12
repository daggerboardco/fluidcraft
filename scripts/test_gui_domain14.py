#!/usr/bin/env python3
"""Real-tool external-domain regression; supply the retained cylindrical STEP fixture.

No fixture or raw evidence is redistributed. This verifies execution and domain
selection, not engineering accuracy. Requires Foundation 14 and solidcraft-cli.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
from test_openfoam14 import run
from validate_fields import validate_saved_field


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('binary', type=Path)
    p.add_argument('fixture', type=Path)
    p.add_argument('case', type=Path)
    a = p.parse_args()
    binary = a.binary.resolve()
    before = hashlib.sha256(binary.read_bytes()).hexdigest()
    assert hashlib.sha256(a.fixture.read_bytes()).hexdigest() == 'a33828f963d8d6cada301e01847c8969026dd2bce416082822bf42cbc372f145'
    run([binary, 'new', a.case, '--geometry', a.fixture, '--scale', '0.001'])
    run([binary, 'mesh', a.case])
    boundary = (a.case/'constant/polyMesh/boundary').read_text()
    for patch in ['xMin', 'xMax', 'yMin', 'yMax', 'zMin', 'zMax']:
        m = re.search(r'\b'+patch+r'\s*\{[^}]*nFaces\s+(\d+)', boundary)
        assert m and int(m[1]) > 0, patch
    quality = run(['checkMesh', '-case', a.case, '-constant'])
    volume = float(re.search(r'Total volume = ([0-9.eE+-]+)', quality)[1].rstrip('.'))
    # Envelope is .0025 x .0025 x .004 m. A solid-interior mesh is <2% of it.
    # Require exterior retention; this is not a mesh-convergence threshold.
    assert 0.95 * 2.5e-8 < volume < 2.5e-8
    assert 'Mesh OK' in quality
    # Short tool-contract solve, pinned to one rank: the default now chooses
    # this computer's cores (#289); do not change physics or acceptance thresholds.
    run(['foamDictionary', a.case/'system/controlDict', '-entry', 'endTime', '-set', '0.0002'])
    run(['foamDictionary', a.case/'system/controlDict', '-entry', 'writeInterval', '-set', '0.0001'])
    run([binary, 'solve', a.case, '--parallel', '1'])
    for field in ['U', 'p', 'phi']:
        validate_saved_field(a.case, '0.0002', field)
    report = a.case/'fluidcraft-run.json'
    saved = report.read_bytes()
    assert json.loads(saved)['state'] == 'completed'
    assert 'already at or beyond endTime' in run([binary, 'solve', a.case, '--parallel', '1'], success=False)
    assert report.read_bytes() == saved
    assert hashlib.sha256(binary.read_bytes()).hexdigest() == before
    print('PASS retained cylinder: exterior volume, flow patches, Mesh OK, finite saved fields, no-op preservation')


if __name__ == '__main__':
    main()
