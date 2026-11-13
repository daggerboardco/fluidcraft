"""Owned mesh process cleanup under direct signals and workflow timeout."""
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import unittest
from check_cpu_workflow import run

@unittest.skipUnless(os.environ.get('FLUIDCRAFT_TEST_BINARY'), 'compiled CLI required')
class MeshCancellation(unittest.TestCase):
    def test_owned_mesher_cleanup(self):
        for mode in ('interrupt', 'terminate', 'timeout'):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as d:
                case = Path(d)
                tool = case / 'blockMesh'
                tool.write_text('''#!/bin/sh
echo $$ > mesh.pid.tmp
mv mesh.pid.tmp mesh.pid
exec sleep 60
''')
                tool.chmod(0o755)
                env = {**os.environ, 'PATH': str(case) + os.pathsep + os.environ['PATH']}
                argv = [os.environ['FLUIDCRAFT_TEST_BINARY'], 'mesh', str(case)]
                child = None
                try:
                    if mode == 'timeout':
                        with self.assertRaises(subprocess.TimeoutExpired):
                            run(argv, case/'timeout.log', env=env, timeout=2)
                    else:
                        child = subprocess.Popen(argv, env=env, stdout=subprocess.PIPE,
                                                 stderr=subprocess.PIPE, start_new_session=True)
                        for _ in range(250):
                            if (case/'mesh.pid').exists():
                                break
                            time.sleep(.02)
                        self.assertTrue((case/'mesh.pid').exists())
                        child.send_signal(signal.SIGINT if mode == 'interrupt' else signal.SIGTERM)
                        _, err = child.communicate(timeout=10)
                        self.assertNotEqual(child.returncode, 0, err)
                    pid = int((case/'mesh.pid').read_text())
                    stat = Path('/proc')/str(pid)/'stat'
                    try:
                        state = stat.read_text().rsplit(') ', 1)[1].split()[0]
                    except FileNotFoundError:
                        state = 'exited'
                    self.assertIn(state, ('Z', 'exited'), 'owned mesher survived cancellation')
                finally:
                    if (case/'mesh.pid').exists():
                        try:
                            os.killpg(int((case/'mesh.pid').read_text()), signal.SIGKILL)
                        except ProcessLookupError:
                            pass
                    if child is not None:
                        if child.poll() is None:
                            child.kill()
                        child.communicate(timeout=5)
