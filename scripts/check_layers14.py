"""Opt-in Foundation 14 layer compatibility experiment, not CFD acceptance."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
from case_patches import layer_patches
from measure_layers import measure


def run(argv, log, success=True):
    with log.open('w') as output:
        result = subprocess.run(list(map(str, argv)), stdout=output, stderr=subprocess.STDOUT, timeout=180)
    if (result.returncode == 0) != success:
        raise RuntimeError('unexpected subprocess status; inspect retained log')
    return log.read_text()


def imported_surface_name(case):
    """Read the single generated surface identity, never the source filename."""
    surfaces = list((case/'constant/geometry').glob('*.stl'))
    if len(surfaces) != 1:
        raise RuntimeError('expected exactly one generated surface')
    return surfaces[0].stem


def check_coverage(case, measurement):
    """Layers on every patch the case's snappyHexMeshDict names and on none other.

    Detects missing extrusion, but sets no engineering coverage threshold."""
    layered = layer_patches(case)
    assert imported_surface_name(case) in layered, layered
    assert set(layered) <= set(measurement), layered
    for patch, measured in measurement.items():
        if patch in layered:
            assert measured['covered_face_fraction'] > 0, patch
        else:
            assert measured['covered_face_fraction'] == 0, patch


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('geometry', type=Path)
    parser.add_argument('--solidcraft', type=Path, required=True)
    parser.add_argument('--scratch', type=Path, required=True)
    parser.add_argument('--scale', type=float, default=0.001)
    args = parser.parse_args()
    args.scratch.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix='layers14-', dir=args.scratch))
    binary = args.binary.resolve()
    hashes = {'binary': hashlib.sha256(binary.read_bytes()).hexdigest(),
              'geometry': hashlib.sha256(args.geometry.read_bytes()).hexdigest()}
    for kind in ['enabled', 'disabled', 'missing-key']:
        case = root/kind
        command = [binary, 'new', case, '--geometry', args.geometry.resolve(), '--scale', args.scale,
                   '--solidcraft', args.solidcraft.resolve()]
        if kind != 'disabled':
            command += ['--layers']
        run(command, root/(kind+'-new.log'))
        dictionary = case/'system/snappyHexMeshDict'
        text = dictionary.read_text()
        if kind == 'enabled':
            text += '\nwriteFlags (layerFields);\n'
        if kind == 'missing-key':
            assert '    nSmoothSurfaceNormals 1;\n' in text
            text = text.replace('    nSmoothSurfaceNormals 1;\n', '')
        dictionary.write_text(text)
        hashes[kind+'_dictionary'] = hashlib.sha256(dictionary.read_bytes()).hexdigest()
        if kind == 'missing-key':
            error = run([binary, 'mesh', case], root/(kind+'-mesh.log'), success=False)
            assert 'nSmoothSurfaceNormals' in error
        else:
            run([binary, 'mesh', case], root/(kind+'-mesh.log'))
            check = run(['checkMesh', '-case', case, '-latestTime'], root/(kind+'-check.log'))
            assert 'Mesh OK.' in check
    measurement = measure(root/'enabled')
    check_coverage(root/'enabled', measurement)
    (root/'measurement.json').write_text(json.dumps({'hashes': hashes, 'patches': measurement}, indent=2, allow_nan=False))
    print('PASS: enabled/disabled mesh quality; missing-key failure propagation; layer diagnostics saved.')
    print('Coverage and thickness are descriptive only; engineering acceptance requires agreed criteria.')


if __name__ == '__main__':
    main()
