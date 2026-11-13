import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest

@unittest.skipUnless(os.environ.get('FLUIDCRAFT_TEST_BINARY'), 'compiled CLI required')
class MutationOwners(unittest.TestCase):
    def test_owner_excludes_other_writers(self):
        binary = str(Path(os.environ['FLUIDCRAFT_TEST_BINARY']).resolve())
        for owner in ['mesh','new']:
            for fail in [False,True]:
                with self.subTest(owner=owner,fail=fail), tempfile.TemporaryDirectory() as d:
                    root=Path(d); case=root/'case'; case.mkdir()
                    tool=root/('blockMesh' if owner=='mesh' else 'exporter')
                    ready=root/'ready'; release=root/'release'
                    payload='solid s\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 1\nendloop\nendfacet\nendsolid s\n'
                    script = ('#!/usr/bin/env python3\nimport pathlib,sys,time\n'
                              'pathlib.Path('+repr(str(ready))+').touch()\n'
                              'deadline=time.monotonic()+15\n'
                              'while not pathlib.Path('+repr(str(release))+').exists():\n'
                              ' if time.monotonic()>deadline: sys.exit(99)\n'
                              ' time.sleep(.01)\n'
                              'if '+repr(fail)+': sys.exit(23)\n')
                    if owner=='new':
                        script+='pathlib.Path(sys.argv[4]).write_text('+repr(payload)+')\n'
                    tool.write_text(script);tool.chmod(0o755)
                    for other in ['snappyHexMesh','checkMesh']:
                        p=root/other;p.write_text('#!/bin/sh\necho "Mesh OK."\n');p.chmod(0o755)
                    geometry=root/'shape.step'; geometry.write_text('fixture')
                    argv=[binary,owner,str(case)]
                    if owner=='new': argv+=['--geometry',str(geometry),'--solidcraft',str(tool)]
                    env={**os.environ,'PATH':str(root)+os.pathsep+os.environ['PATH']}
                    child=subprocess.Popen(argv,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
                    try:
                        end=time.monotonic()+10
                        while not ready.exists() and child.poll() is None and time.monotonic()<end: time.sleep(.01)
                        self.assertTrue(ready.exists())
                        self.assertTrue((case/'.fluidcraft-run.lock').exists())
                        def snapshot():
                            return {str(p.relative_to(case)):hashlib.sha256(p.read_bytes()).hexdigest() for p in case.rglob('*') if p.is_file()}
                        before=snapshot()
                        for args in [['mesh'],['new','--overwrite'],['solve']]:
                            r=subprocess.run([binary,args[0],str(case),*args[1:]],env=env,capture_output=True,timeout=5)
                            self.assertNotEqual(r.returncode,0)
                            self.assertIn(b'locked',r.stderr)
                            self.assertEqual(before,snapshot())
                        release.touch();out,err=child.communicate(timeout=10)
                        self.assertEqual(child.returncode==0,not fail,err)
                        self.assertFalse((case/'.fluidcraft-run.lock').exists())
                    finally:
                        release.touch()
                        if child.poll() is None:
                            try: child.communicate(timeout=5)
                            except subprocess.TimeoutExpired:
                                child.kill();child.communicate(timeout=5)
