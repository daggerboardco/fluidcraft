"""CLI read-only contract tests. Set FLUIDCRAFT_TEST_BINARY to enable execution.

Solve runs pin `--parallel 1`: the default now chooses this computer's cores
(#289), and these tests are about the report and lock contract, not the rank
count.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import unittest


@unittest.skipUnless(os.environ.get('FLUIDCRAFT_TEST_BINARY'), 'set FLUIDCRAFT_TEST_BINARY')
class Results(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.case = self.root/'case'
        self.case.mkdir()
        self.binary = str(Path(os.environ['FLUIDCRAFT_TEST_BINARY']).resolve())
        self.solver = self.root/'solver'
        self.solver.write_text('#!/bin/sh\necho "smoothSolver: Solving for Ux, Initial residual = 0.1, Final residual = 0.000001, No Iterations 1"\necho End\n')
        self.solver.chmod(0o755)

    def run_cli(self, *args, success=True, empty_path=False):
        env = dict(os.environ)
        if empty_path:
            env['PATH'] = str(self.root/'no-tools')
        result = subprocess.run([self.binary, *map(str, args)], capture_output=True, env=env, timeout=20)
        self.assertEqual(result.returncode == 0, success, result.stderr.decode())
        return result

    def snapshot(self):
        return {str(p.relative_to(self.case)): (hashlib.sha256(p.read_bytes()).hexdigest(), p.stat().st_mtime_ns)
                for p in self.case.rglob('*') if p.is_file()}

    def test_saved_inspection_is_read_only_without_tools(self):
        self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1')
        before = self.snapshot()
        for cmd in ['results', 'monitor']:
            self.run_cli(cmd, self.case, empty_path=True)
            self.run_cli(cmd, self.case, '--threshold', '0', empty_path=True, success=False)
        self.assertEqual(before, self.snapshot())

    def test_failed_run_replaces_previous_success(self):
        self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1')
        self.solver.write_text('#!/bin/sh\nexit 23\n')
        self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1', success=False)
        self.assertEqual(json.loads((self.case/'fluidcraft-run.json').read_text())['state'], 'failed')
        self.run_cli('results', self.case, success=False, empty_path=True)

    def test_missing_malformed_and_incomplete_report(self):
        for data in [None, '{', '{}', '{"version":1,"state":"running","ranks":1,"result":null}']:
            if data is not None:
                (self.case/'fluidcraft-run.json').write_text(data)
            before = self.snapshot()
            self.run_cli('monitor', self.case, success=False, empty_path=True)
            self.assertEqual(before, self.snapshot())

    def test_external_logs_and_invalid_thresholds(self):
        log = self.case/'solver.log'
        good = 'smoothSolver: Solving for p, Initial residual = 1, Final residual = 0.000001, No Iterations 2\nEnd\n'
        for text, success in [(good, True), (good.replace('End', ''), False), (good+'FOAM FATAL ERROR\n', False), (good+'Final residual = nan\n', False), (good.replace('0.000001', 'inf'), False)]:
            log.write_text(text)
            before = self.snapshot()
            for command in ['results', 'monitor']:
                self.run_cli(command, self.case, '--log', log, success=success, empty_path=True)
            self.assertEqual(before, self.snapshot())
        log.write_text(good)
        for threshold in ['NaN', 'inf', '-1']:
            self.run_cli('results', self.case, '--log', log, '--threshold='+threshold, success=False)

    def test_review_malformed_and_appended_logs(self):
        good = 'Solving for p, Initial residual = 1, Final residual = 0.000001\n'
        broken = 'Solving for Ux, Initial residual = 1, Final residual = broken\n'
        log = self.case/'review.log'
        for text in [good + broken + 'End\n', good + 'End\nCreate time\nTime = 0.1\n', good + 'Final residual = -infinity\nEnd\n']:
            log.write_text(text)
            self.run_cli('results', self.case, '--log', log, success=False)
        self.solver.write_text('#!/bin/sh\nprintf ' + repr(good + broken) + '\n')
        self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1', success=False)
        self.run_cli('results', self.case, success=False)

    def test_singular_solver_outcome_is_not_dropped(self):
        text = ('smoothSolver: Solving for Ux, Initial residual = 1, '
                'Final residual = 0.000001, No Iterations 1' + chr(10) +
                'PCG:  Solving for p:  solution singularity' + chr(10) + 'End' + chr(10))
        log = self.case/'singular.log'
        log.write_text(text)
        for command in ['results', 'monitor']:
            result = self.run_cli(command, self.case, '--log', log, success=False, empty_path=True)
            self.assertIn(b'singularity', result.stderr)
        self.solver.write_text('#!/bin/sh' + chr(10) + "cat <<'EOF'" + chr(10) + text + 'EOF' + chr(10))
        result = self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1', success=False)
        self.assertIn(b'singularity', result.stderr)
        self.assertEqual(json.loads((self.case/'fluidcraft-run.json').read_text())['state'], 'failed')
        self.run_cli('results', self.case, success=False, empty_path=True)

    def test_lock_blocks_execution_and_inspection(self):
        (self.case/'.fluidcraft-run.lock').write_text('')
        before = self.snapshot()
        self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1', success=False)
        self.run_cli('results', self.case, success=False)
        self.run_cli('mesh', self.case, success=False)
        self.run_cli('new', self.case, '--overwrite', success=False)
        self.assertEqual(before, self.snapshot())

    def test_actual_overlapping_execution(self):
        ready = self.root/'solver-ready'
        release = self.root/'solver-release'
        # Wait for solver entry after atomic report publication, then hold it
        # until competing operations finish. A lock or sleep is not a barrier.
        self.solver.write_text(chr(10).join([
            '#!/bin/sh',
            f'touch "{ready}"',
            f'while [ ! -f "{release}" ]; do sleep 0.01; done',
            'echo "Solving for p, Initial residual = 1, Final residual = 0.000001"',
            '',
        ]))
        first = subprocess.Popen([self.binary, 'solve', str(self.case), '--solver', str(self.solver), '--parallel', '1'], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            for _ in range(100):
                if ready.exists():
                    break
                time.sleep(0.01)
            self.assertTrue(ready.exists(), 'solver did not reach ready barrier')
            self.assertTrue((self.case/'.fluidcraft-run.lock').exists())
            self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1', success=False)
            before = self.snapshot()
            self.run_cli('mesh', self.case, success=False)
            self.run_cli('new', self.case, '--overwrite', success=False)
            self.assertEqual(before, self.snapshot())
            self.run_cli('monitor', self.case, success=False)
            release.touch()
            first.communicate(timeout=10)
            self.assertEqual(first.returncode, 0)
            self.run_cli('results', self.case)
        finally:
            release.touch()
            if first.poll() is None:
                first.kill()
                first.communicate()

    def test_nonfinite_solver_output_fails(self):
        self.solver.write_text('#!/bin/sh\necho "Solving for p, Initial residual = 1, Final residual = inf"\n')
        self.run_cli('solve', self.case, '--solver', self.solver, '--parallel', '1', success=False)
        self.run_cli('monitor', self.case, success=False)


if __name__ == '__main__':
    unittest.main()
