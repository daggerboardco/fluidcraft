"""Fresh washer geometry-to-results workflow; operational evidence, not CFD validation."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
from case_patches import flow_patches
from measure_layers import clean
from validate_fields import validate_saved_field


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def completed_at_one_second(log):
    times = re.findall(r'^Time = ([^\r\n]+)$', log, re.M)
    return bool(times) and times[-1].strip() in ('1', '1s')


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def snapshot(case):
    return {str(p.relative_to(case)): [sha(p), p.stat().st_mtime_ns]
            for p in case.rglob('*') if p.is_file()}


def scalar_boundary(text, patch, count):
    match = re.search(r'\b' + re.escape(patch) + r'\s*\{([^{}]*)\}', clean(text))
    require(match is not None, 'missing flux patch')
    uniform = re.search(r'\bvalue\s+uniform\s+([^;]+);', match[1])
    if uniform:
        data = [float(uniform[1])] * count
    else:
        found = re.search(r'\bvalue\s+nonuniform\s+List<scalar>\s+(\d+)\s*\((.*?)\)\s*;', match[1], re.S)
        require(found is not None and int(found[1]) == count, 'flux count mismatch')
        data = list(map(float, found[2].split()))
    require(len(data) == count and all(map(math.isfinite, data)), 'invalid flux')
    return data


def flow_through(case, flux):
    """Total flux in through the faces that set the flow and out through those that fix
    the pressure, read from the case's 0/U and 0/p (the box's patches are xMin ... zMax)."""
    inflow, pressure = flow_patches(case)
    require(inflow and pressure, 'no face sets the flow or fixes the pressure')
    total = {'in': sum(flux[p] for p in inflow), 'out': sum(flux[p] for p in pressure)}
    require(total['in'] < 0 and total['out'] > 0, 'no flow in through the inflow faces and out at the pressure faces')
    return total


def run(argv, log, *, env=None, timeout=900, residual_diagnostic=False):
    with log.open('w') as stream:
        result = subprocess.Popen(list(map(str, argv)), stdout=stream, stderr=subprocess.STDOUT, env=env)
        try:
            result.wait(timeout=timeout)
        except BaseException:
            result.terminate()
            try:
                result.wait(timeout=15)
            except subprocess.TimeoutExpired:
                result.kill(); result.wait()
            raise
    diagnostic_failure = (residual_diagnostic and result.returncode == 1 and
                          'Error: RESIDUAL CHECK FAILED: not all recorded residuals meet the threshold' in log.read_text())
    require(result.returncode == 0 or diagnostic_failure, 'command failed; inspect retained ' + log.name)
    return log.read_text()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('geometry', type=Path, help='SolidCraft step-conformance washer.step, millimetres')
    parser.add_argument('--solidcraft', type=Path, required=True)
    parser.add_argument('--scratch', type=Path, required=True)
    args = parser.parse_args()
    binary, geometry, exporter = (p.resolve() for p in [args.binary, args.geometry, args.solidcraft])
    args.scratch.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix='cpu-workflow-', dir=args.scratch))
    report = {'status': 'running', 'claim': 'operational workflow, not numerical or experimental validation',
              'scale_to_metres': 0.001, 'inputs': {k: sha(p) for k,p in
              [('binary',binary),('geometry',geometry),('exporter',exporter)]}, 'cases': {}}
    receipt = root/'evidence.json'
    def save():
        receipt.write_text(json.dumps(report, indent=2, allow_nan=False))
    save()
    print('Evidence directory:', root, flush=True)
    try:
        require('OpenFOAM found: 14' in run([binary,'check'],root/'version.log'), 'requires Foundation 14')
        require('solidcraft-cli 0.40.1' in run([exporter,'--version'],root/'exporter-version.log'), 'requires SolidCraft 0.40.1')
        report['versions'] = {'OpenFOAM': '14', 'SolidCraft': '0.40.1',
                              'MPI': run(['mpirun','--version'],root/'mpi-version.log').splitlines()[0]}
        # Wrapper records actual tool output, without changing arguments/settings.
        solver = shutil.which('foamRun')
        require(solver is not None, 'missing foamRun')
        wrapper = root/'record-solver'
        wrapper.write_text('#!/usr/bin/env python3\nimport os,subprocess,sys\nfrom pathlib import Path\nr=subprocess.run('+repr([solver])+'+sys.argv[1:],capture_output=True)\nif os.environ.get("OMPI_COMM_WORLD_RANK","0")=="0": Path("solver.log").write_bytes(r.stdout+b"\\n"+r.stderr)\nsys.stdout.buffer.write(r.stdout)\nsys.stderr.buffer.write(r.stderr)\nsys.exit(r.returncode)\n')
        wrapper.chmod(0o755)
        for name,ranks in [('serial',1),('parallel',2)]:
            case = root/name
            run([binary,'new',case,'--geometry',geometry,'--scale','.001','--solidcraft',exporter],root/(name+'-new.log'))
            stls = list((case/'constant/geometry').glob('*.stl'))
            require(len(stls)==1, 'expected one imported surface')
            stl = stls[0]
            vertices = [tuple(map(float,v.split())) for v in re.findall(r'\bvertex\s+([^\n]+)',stl.read_text())]
            bounds = [[min(v[i] for v in vertices) for i in range(3)], [max(v[i] for v in vertices) for i in range(3)]]
            expected = [[-.02,-.02,0],[.02,.02,.003]]
            require(all(abs(bounds[j][i]-expected[j][i])<1e-7 for j in range(2) for i in range(3)), 'not the expected millimetre washer')
            surface = run(['surfaceCheck',stl],root/(name+'-surface.log'))
            for marker in ['Surface is closed.', 'Number of unconnected parts : 1', 'Number of zones (connected area with consistent normal) : 1']:
                require(marker in surface, 'surface validation failed')
            inputs = {str(p.relative_to(case)): sha(p) for folder in ['0','system','constant']
                      for p in (case/folder).rglob('*') if p.is_file()}
            print(name+': imported surface validated; meshing',flush=True)
            run([binary,'mesh',case],root/(name+'-mesh.log'))
            check = run(['checkMesh','-case',case],root/(name+'-check.log'))
            require('Mesh OK.' in check and 'Number of regions: 1 (OK).' in check, 'mesh quality/region failed')
            patches = {}
            for patch,body in re.findall(r'(\w+)\s*\{([^{}]*)\}',clean((case/'constant/polyMesh/boundary').read_text())):
                n = re.search(r'\bnFaces\s+(\d+);',body)
                if n: patches[patch]=int(n[1])
            require(set(patches)=={'xMin','xMax','yMin','yMax','zMin','zMax',stl.stem} and all(patches.values()), 'wrong fluid region: missing or empty boundary')
            mesh_hashes = {p.name:sha(p) for p in (case/'constant/polyMesh').iterdir() if p.is_file()}
            volume = float(re.search(r'Total volume\s*=\s*(\S+)',check)[1].rstrip('.'))
            require(volume>0 and math.isfinite(volume), 'invalid volume')
            entry = {'ranks':ranks,'bounds_m':bounds,'patch_faces':patches,'fluid_volume_m3':volume,
                     'input_hashes':inputs,'mesh_hashes':mesh_hashes,'state':'meshed'}
            report['cases'][name]=entry; save()
            print(name+': mesh and fluid boundaries checked; solving to generated endTime=1',flush=True)
            run([binary,'solve',case,'--solver',wrapper,'--parallel',ranks],root/(name+'-solve.log'))
            log = (case/'solver.log').read_text()
            require(re.search(r'nProcs\s*:\s*'+str(ranks)+r'\b',log) is not None, 'actual rank count missing')
            require(completed_at_one_second(log) and re.search(r'^End\s*$',log,re.M) is not None, 'final time/completion missing')
            require(not re.search(r'\b(?:nan|inf)\b',log,re.I),'nonfinite solver output')
            fields = {}
            for field in ['U','p','phi']:
                path=case/'1'/field; data=path.read_text()
                validate_saved_field(case, '1', field)
                fields[field]=sha(path)
            flux={p:sum(scalar_boundary((case/'1/phi').read_text(),p,n)) for p,n in patches.items()}
            through = flow_through(case, flux)
            entry.update({'state':'completed','final_time':1,'field_hashes':fields,'boundary_flux_m3_s':flux,
                          'relative_flux_imbalance':abs(sum(flux.values()))/abs(through['in'])})
            saved=json.loads((case/'fluidcraft-run.json').read_text())
            require(saved['state']=='completed' and saved['ranks']==ranks,'saved report mismatch')
            before=snapshot(case)
            entry['residual_diagnostics'] = {}
            for command in ['results','monitor']:
                output = run([binary,command,case],root/(name+'-'+command+'.log'),env={**os.environ,'PATH':''}, residual_diagnostic=True)
                entry['residual_diagnostics'][command] = 'failed' if 'Error: RESIDUAL CHECK FAILED:' in output else 'passed'
            require(before==snapshot(case),'inspection modified case')
            entry['read_only_inspection']=True
            entry['artifact_hashes']={k:v[0] for k,v in before.items()}
            save();print(name+': PASS saved fields, actual ranks, read-only inspection',flush=True)
        require(report['cases']['serial']['mesh_hashes']==report['cases']['parallel']['mesh_hashes'], 'serial/parallel mesh differs')
        require(report['inputs']=={k:sha(p) for k,p in [('binary',binary),('geometry',geometry),('exporter',exporter)]},'inputs changed during run')
        report['status']='passed';save()
        print('PASS fresh serial/two-rank workflow. Flux imbalance is measured, not an approved accuracy threshold.',flush=True)
    except BaseException as error:
        report['status']='failed'; report['failure_type']=type(error).__name__; save();raise


if __name__=='__main__':
    main()
