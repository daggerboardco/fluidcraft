import json, os, subprocess, tempfile, unittest
from pathlib import Path

class Materials(unittest.TestCase):
    @unittest.skipUnless(os.environ.get('FLUIDCRAFT_TEST_BINARY'), 'compiled CLI required')
    def test_material_workflow(self):
        binary=os.environ['FLUIDCRAFT_TEST_BINARY']
        def run(*args): return subprocess.run([binary,*map(str,args)],capture_output=True,text=True)
        with tempfile.TemporaryDirectory() as td:
            root=Path(td)
            for name,t in [('water',293.15),('dry_air',300),('therminol_66',350),('liquid_sodium',600)]:
                r=run('fluid','--name',name,'--temperature-k',t)
                self.assertEqual(r.returncode,0,r.stderr);s=json.loads(r.stdout)
                self.assertEqual(s['kinematic_viscosity_m2_s'],s['dynamic_viscosity_pa_s']/s['density_kg_m3'])
                case=root/name;r=run('new',case,'--fluid',name,'--temperature-k',t)
                self.assertEqual(r.returncode,0,r.stderr)
                snapshot=case/'fluidcraft-material.json';before=snapshot.read_bytes()
                self.assertEqual(json.loads(before),s)
                transport=(case/'constant/transportProperties').read_text()
                for key,field in [('rho','density_kg_m3'),('mu','dynamic_viscosity_pa_s'),('nu','kinematic_viscosity_m2_s')]:
                    v=float(next(line.split()[1].rstrip(';') for line in transport.splitlines() if line.startswith(key+' ')))
                    self.assertEqual(v,s[field])
                self.assertNotEqual(run('new',case,'--overwrite','--fluid',name,'--temperature-k',1).returncode,0)
                self.assertEqual(snapshot.read_bytes(),before)
            d=json.loads((root/'water/fluidcraft-material.json').read_text())['definition']
            source=root/'custom.json';source.write_text(json.dumps(d));case=root/'custom'
            override=root/'override.json';override.write_text(json.dumps(dict(density_kg_m3=800,reason='synthetic test measurement')))
            r=run('new',case,'--fluid-file',source,'--temperature-k',300,'--fluid-overrides',override)
            self.assertEqual(r.returncode,0,r.stderr)
            snapshot=case/'fluidcraft-material.json';before=snapshot.read_bytes()
            self.assertEqual(json.loads(before)['density_kg_m3'],800)
            source.write_text('{}');self.assertEqual(snapshot.read_bytes(),before)

            # Regeneration must not silently mix default transport with old material provenance.
            transport=(case/'constant/transportProperties').read_bytes()
            r=run('new',case,'--overwrite')
            self.assertNotEqual(r.returncode,0)
            self.assertEqual(snapshot.read_bytes(),before)
            self.assertEqual((case/'constant/transportProperties').read_bytes(),transport)
            for filename in ['physicalProperties','thermophysicalProperties']:
                conflict=case/'constant'/filename;conflict.write_text('preserved custom dictionary')
                r=run('new',case,'--overwrite','--fluid','water','--temperature-k',300)
                self.assertNotEqual(r.returncode,0)
                self.assertEqual(snapshot.read_bytes(),before)
                self.assertEqual((case/'constant/transportProperties').read_bytes(),transport)
                self.assertEqual(conflict.read_text(),'preserved custom dictionary')
                conflict.unlink()
            r=run('new',case,'--overwrite','--fluid','water','--temperature-k',310)
            self.assertEqual(r.returncode,0,r.stderr)
            self.assertEqual(json.loads(snapshot.read_bytes())['temperature_k'],310)
