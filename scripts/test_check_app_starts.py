"""The start check passes only when the program is still running after the wait."""
import contextlib
import io
from pathlib import Path
import stat
import sys
import tempfile
import time
import unittest

import check_app_starts


def executable(path, body):
    path.write_text('#!/usr/bin/env python3\n' + body)
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


class StartCheck(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        # Stand-in for ImageMagick's `import`: writes its last argument.
        self.grab = executable(self.dir / 'import', '''
import sys
open(sys.argv[-1], 'wb').write(b'png')
''')

    def run_check(self, *command, seconds='1', shot=None):
        extra = ['--screenshot', str(shot), '--import', str(self.grab)] if shot else []
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = check_app_starts.main(['--seconds', seconds, *extra, '--', *command])
        return code, stdout.getvalue(), stderr.getvalue()

    def test_a_program_that_stays_up_passes_and_is_stopped(self):
        pid_file = self.dir / 'pid'
        program = executable(self.dir / 'app', f'''
import os, time
open({str(pid_file)!r}, 'w').write(str(os.getpid()))
time.sleep(60)
''')
        started = time.monotonic()
        code, out, _ = self.run_check(str(program))
        self.assertEqual(code, 0)
        self.assertIn('still running after 1 s', out)
        self.assertLess(time.monotonic() - started, 20)
        pid = int(pid_file.read_text())
        with self.assertRaises(ProcessLookupError):
            check_app_starts.os.kill(pid, 0)

    def test_a_program_that_exits_fails_with_its_output(self):
        code, _, err = self.run_check(sys.executable, '-c',
                                      'import sys; print("no display found"); sys.exit(3)')
        self.assertEqual(code, 1)
        self.assertIn('exited with code 3', err)
        self.assertIn('no display found', err)

    def test_a_program_that_exits_cleanly_early_also_fails(self):
        code, _, err = self.run_check(sys.executable, '-c', 'pass')
        self.assertEqual(code, 1)
        self.assertIn('exited with code 0', err)

    def test_keeps_a_screenshot_while_it_runs(self):
        shot = self.dir / 'shots' / 'start.png'
        code, out, _ = self.run_check(sys.executable, '-c', 'import time; time.sleep(60)',
                                      shot=shot)
        self.assertEqual(code, 0)
        self.assertEqual(shot.read_bytes(), b'png')
        self.assertIn(str(shot), out)

    def test_a_missing_program_fails(self):
        code, _, err = self.run_check(str(self.dir / 'nothing-here'))
        self.assertEqual(code, 1)
        self.assertIn('could not start', err)


if __name__ == '__main__':
    unittest.main()
