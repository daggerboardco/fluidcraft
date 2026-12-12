#!/usr/bin/env python3
"""Opt-in Foundation 14 tool-contract tests. Source its environment before running."""
from validate_fields import validate_saved_field
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def run(args, *, env=None, success=True):
    result = subprocess.run([str(a) for a in args], env=env, capture_output=True, text=True, timeout=90)
    if (result.returncode == 0) != success:
        raise AssertionError(f'Unexpected result for {Path(str(args[0])).name}: exit {result.returncode}')
    return result.stdout + result.stderr


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('--scratch', type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve()
    args.scratch.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix='of14-contract-', dir=args.scratch))
    assert 'OpenFOAM found: 14' in run([binary, 'check'])
    real_solver = shutil.which('foamRun')
    assert real_solver
    wrapper = root / 'record-solver'
    wrapper.write_text('#!/usr/bin/env python3\nimport subprocess,sys,os\nfrom pathlib import Path\nr=subprocess.run([' + repr(real_solver) + ']+sys.argv[1:],capture_output=True)\n(Path("tool-solver.log").write_bytes(r.stdout+b"\\n"+r.stderr) if os.environ.get("OMPI_COMM_WORLD_RANK", "0") == "0" else None)\nsys.stdout.buffer.write(r.stdout)\nsys.stderr.buffer.write(r.stderr)\nsys.exit(r.returncode)\n')
    wrapper.chmod(0o755)
    for name, ranks in [('serial', 1), ('parallel', 2)]:
        case = root / name
        run([binary, 'new', case])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'endTime', '-set', '0.0002'])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'writeInterval', '-set', '0.0001'])
        run([binary, 'mesh', case])
        if ranks == 2:
            dictionary = case/'system/decomposeParDict'
            run(['foamDictionary', dictionary, '-entry', 'numberOfSubdomains', '-set', 3])
            with dictionary.open('a') as stream:
                stream.write('\ncustomPreserved { marker 17; }\n')
        run([binary, 'solve', case, '--solver', wrapper, '--parallel', ranks])
        if ranks == 2:
            assert '2' == run(['foamDictionary', dictionary, '-entry', 'numberOfSubdomains', '-value']).strip()
            assert 'scotch' == run(['foamDictionary', dictionary, '-entry', 'method', '-value']).strip()
            assert '17' == run(['foamDictionary', dictionary, '-entry', 'customPreserved/marker', '-value']).strip()

        log = (case/'tool-solver.log').read_text()
        assert re.search(r'nProcs\s*:\s*' + str(ranks) + r'\b', log)
        assert 'End' in log and 'Solving for ' in log
        assert not re.search(r'\b(?:nan|inf)\b', log, re.I)
        for field in ['U', 'p', 'phi']:
            data = (case/'0.0002'/field).read_text()
            validate_saved_field(case, '0.0002', field)
        # Every saved time must reach the case root, not just the latest
        # (#291): the intermediate time proves the parallel path reconstructs
        # the full history, as the serial path writes it.
        for field in ['U', 'p', 'phi']:
            validate_saved_field(case, '0.0001', field)
        assert 'Mesh OK' in run(['checkMesh', '-case', case, '-latestTime'])
        if ranks == 2:
            assert (case/'processor0').is_dir() and (case/'processor1').is_dir()
            assert not (case/'processor2').exists()
        def snapshot():
            return {str(p.relative_to(case)): (hashlib.sha256(p.read_bytes()).hexdigest(), p.stat().st_mtime_ns)
                    for p in case.rglob('*') if p.is_file()}
        before = snapshot()
        report = json.loads((case/'fluidcraft-run.json').read_text())
        assert report['state'] == 'completed' and report['ranks'] == ranks
        for command in ['results', 'monitor']:
            run([binary, command, case], env={**os.environ, 'PATH': ''})
        assert before == snapshot()
        text = run([binary, 'solve', case, '--parallel', ranks], success=False)
        assert 'already at or beyond endTime' in text
        assert before == snapshot(), 'rejected rerun modified completed case'
        run(['foamDictionary', case/'system/controlDict', '-entry', 'stopAt', '-set', 'writeNow'])
        before = snapshot()
        text = run([binary, 'solve', case, '--parallel', ranks], success=False)
        assert 'already at or beyond endTime' in text
        assert before == snapshot(), 'alternate stop mode erased completed evidence'
        run(['foamDictionary', case/'system/controlDict', '-entry', 'stopAt', '-set', 'endTime'])
        # Below half a fixed timestep, no iteration is performed.
        run(['foamDictionary', case/'system/controlDict', '-entry', 'adjustTimeStep', '-set', 'no'])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'endTime', '-set', '0.00021'])
        before = snapshot()
        text = run([binary, 'solve', case, '--parallel', ranks], success=False)
        assert 'half the effective timestep' in text
        assert before == snapshot(), 'half-step refusal modified completed evidence'
        # Adaptive restart uses saved deltaT, not controlDict deltaT.
        run(['foamDictionary', case/'system/controlDict', '-entry', 'deltaT', '-set', '0.000001'])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'adjustTimeStep', '-set', 'yes'])
        before = snapshot()
        text = run([binary, 'solve', case, '--parallel', ranks], success=False)
        assert 'half the effective timestep' in text
        assert before == snapshot(), 'restart timestep refusal modified evidence'
        run(['foamDictionary', case/'system/controlDict', '-entry', 'adjustTimeStep', '-set', 'no'])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'deltaT', '-set', '0.0001'])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'endTime', '-set', '0.0003'])
        run([binary, 'solve', case, '--parallel', ranks])
        assert json.loads((case/'fluidcraft-run.json').read_text())['state'] == 'completed'
        for field in ['U', 'p', 'phi']:
            validate_saved_field(case, '0.0003', field)
        print(f'PASS {name}: actual ranks, finite fields, mesh verdict, read-only inspection, half-step/restart refusal, valid continuation')
    default = root/'default-solver'
    run([binary, 'new', default])
    run(['foamDictionary', default/'system/controlDict', '-entry', 'endTime', '-set', '0.0002'])
    run([binary, 'mesh', default])
    run([binary, 'solve', default, '--parallel', '1'])
    print('PASS default foamRun selection')
    run([binary, 'solve', root/'serial', '--parallel', 0], success=False)
    missing = root/'missing-solver'
    run([binary, 'new', missing])
    run([binary, 'mesh', missing])
    text = run([binary, 'solve', missing, '--solver', 'fluidcraft-missing-solver', '--parallel', '1'], success=False)
    assert 'fluidcraft-missing-solver' in text
    assert json.loads((missing/'fluidcraft-run.json').read_text())['state'] == 'failed'
    run([binary, 'mesh', root/'missing-case'], success=False)
    # Missing executable environment must fail, not report an available version.
    empty = root/'empty-path'; empty.mkdir()
    run([binary, 'check'], env={**os.environ, 'PATH': str(empty)}, success=False)
    # Force each subprocess stage to fail, while using real tools for earlier stages.
    for tool in ['checkMesh', 'foamDictionary', 'decomposePar', 'reconstructPar']:
        case = root/('fail-' + tool)
        run([binary, 'new', case])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'endTime', '-set', '0.0002'])
        run(['foamDictionary', case/'system/controlDict', '-entry', 'writeInterval', '-set', '0.0001'])
        if tool != 'checkMesh':
            run([binary, 'mesh', case])
        shim = root/('shim-' + tool); shim.mkdir()
        fake = shim/tool
        fake.write_text('#!/bin/sh\necho controlled-tool-failure >&2\nexit 23\n')
        fake.chmod(0o755)
        env = {**os.environ, 'PATH': str(shim) + os.pathsep + os.environ['PATH']}
        command = [binary, 'mesh', case] if tool == 'checkMesh' else [binary, 'solve', case, '--parallel', 2]
        text = run(command, env=env, success=False)
        assert 'controlled-tool-failure' in text
        if tool != 'checkMesh':
            report = json.loads((case/'fluidcraft-run.json').read_text())
            assert report['state'] == 'failed' and report['ranks'] == 2
            run([binary, 'results', case], success=False, env={**os.environ, 'PATH': ''})
        print(f'PASS {tool}: failure propagated')
    probes = root/'probe-path'; probes.mkdir()
    block = probes/'blockMesh'
    block.write_text('#!/bin/sh\necho "Using: OpenFOAM-14" >&2\nexit 0\n')
    block.chmod(0o755)
    env = {**os.environ, 'PATH': str(probes)}
    assert 'OpenFOAM found: 14' in run([binary, 'check'], env=env)
    block.write_text('#!/bin/sh\necho "Using: OpenFOAM-14"\nexit 23\n')
    run([binary, 'check'], env=env, success=False)
    print('PASS version subprocess status and stderr contracts')
    print('PASS negative paths: zero ranks, missing solver/case/tools')
    print('Tool compatibility only: not numerical or experimental acceptance.')


if __name__ == '__main__':
    main()
