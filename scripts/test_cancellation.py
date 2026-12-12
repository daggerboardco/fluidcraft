"""Linux CLI cancellation regressions, isolated from the test runner's signals.

Solve runs pin one rank (#289): the default now chooses this computer's cores;
these regressions are about the serial run's cleanup.
"""
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import unittest

@unittest.skipUnless(os.environ.get('FLUIDCRAFT_TEST_BINARY'), 'set FLUIDCRAFT_TEST_BINARY')
class Cancellation(unittest.TestCase):
    def test_serial_signal_cleanup(self):
        for sig in [signal.SIGINT, signal.SIGTERM]:
            with self.subTest(signal=sig), tempfile.TemporaryDirectory() as directory:
                case = Path(directory)
                solver = case/'solver'
                solver.write_text('#!/bin/sh\necho $$ > solver.pid\nexec sleep 60\n')
                solver.chmod(0o755)
                child = subprocess.Popen([os.environ['FLUIDCRAFT_TEST_BINARY'], 'solve', str(case), '--solver', str(solver), '--parallel', '1'], stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
                pid = None
                try:
                    for _ in range(250):
                        if (case/'solver.pid').exists(): break
                        time.sleep(.02)
                    pid = int((case/'solver.pid').read_text())
                    child.send_signal(sig)
                    stdout, stderr = child.communicate(timeout=10)
                    self.assertNotEqual(child.returncode, 0, stdout)
                    self.assertFalse((Path('/proc')/str(pid)).exists(), stderr)
                    self.assertFalse((case/'.fluidcraft-run.lock').exists())
                    self.assertEqual(json.loads((case/'fluidcraft-run.json').read_text())['state'], 'failed')
                finally:
                    if child.poll() is None: child.kill()
                    child.communicate()
                    if pid is not None:
                        try: os.killpg(pid, signal.SIGKILL)
                        except ProcessLookupError: pass

    def test_leader_exit_cleans_descendants(self):
        import sys
        for close_pipes in [False, True]:
            with self.subTest(close_pipes=close_pipes), tempfile.TemporaryDirectory() as directory:
                case = Path(directory)
                solver = case/'solver'
                solver.write_text('#!'+sys.executable+'\nimport os,signal,time\npid=os.fork()\nif pid==0:\n signal.signal(signal.SIGTERM,signal.SIG_IGN)\n open("descendant.pid","w").write(str(os.getpid()))\n'+(' os.close(1);os.close(2)\n' if close_pipes else '')+' while True: time.sleep(.02)\nelse:\n while not os.path.exists("descendant.pid"): time.sleep(.01)\n print("Solving for p, Initial residual = 1, Final residual = 0.000001",flush=True)\n')
                solver.chmod(0o755)
                try:
                    result = subprocess.run([os.environ['FLUIDCRAFT_TEST_BINARY'],'solve',str(case),'--solver',str(solver),'--parallel','1'],capture_output=True,timeout=10)
                    self.assertEqual(result.returncode,0,result.stderr)
                    pid=int((case/'descendant.pid').read_text())
                    stat=Path('/proc')/str(pid)/'stat'
                    self.assertTrue(not stat.exists() or stat.read_text().rsplit(') ',1)[1].split()[0]=='Z')
                    self.assertFalse((case/'.fluidcraft-run.lock').exists())
                finally:
                    if (case/'descendant.pid').exists():
                        try: os.kill(int((case/'descendant.pid').read_text()),signal.SIGKILL)
                        except ProcessLookupError: pass
