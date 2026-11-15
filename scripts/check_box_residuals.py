"""Opt-in full-duration box residual diagnostic; not physical validation."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import tempfile

from check_cpu_workflow import run, snapshot
from validate_fields import validate_saved_field


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('--scratch', type=Path, required=True)
    args = parser.parse_args()
    args.scratch.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix='box-residual-', dir=args.scratch)).resolve()
    binary = root / 'fluidcraft'
    shutil.copy2(args.binary.resolve(), binary)
    binary_hash = hashlib.sha256(binary.read_bytes()).hexdigest()
    assert 'OpenFOAM found: 14' in run([binary, 'check'], root/'version.log')
    evidence = {'binary_sha256': binary_hash, 'threshold': 1e-5,
                'claim': 'linear residual diagnostic only', 'cases': {}}
    for name, ranks in [('serial', 1), ('parallel', 2)]:
        case = root/name
        run([binary, 'new', case], root/(name+'-new.log'))
        inputs = snapshot(case)
        run([binary, 'mesh', case], root/(name+'-mesh.log'))
        run([binary, 'solve', case, '--parallel', ranks], root/(name+'-solve.log'))
        report = json.loads((case/'fluidcraft-run.json').read_text())
        assert report['state'] == 'completed' and report['ranks'] == ranks
        for field in ['U', 'p', 'phi']:
            validate_saved_field(case, '1', field)
        before = snapshot(case)
        for command in ['results', 'monitor']:
            output = run([binary, command, case], root/(name+'-'+command+'.log'),
                         env={**os.environ, 'PATH': ''})
            assert 'all-recorded-residuals-below@1e-5: true' in output
        assert before == snapshot(case)
        maximum = float(re.search(r'max final residual: (\S+)', output)[1])
        evidence['cases'][name] = {'ranks': ranks, 'max_final_residual': maximum,
                                   'input_snapshot': inputs, 'saved_snapshot': before}
        print(name, 'PASS', maximum, flush=True)
    assert hashlib.sha256(binary.read_bytes()).hexdigest() == binary_hash
    (root/'evidence.json').write_text(json.dumps(evidence, indent=2))
    print('PASS full-duration saved box diagnostics; not accuracy validation', flush=True)


if __name__ == '__main__':
    main()
