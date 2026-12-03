"""The Evidence block printed for pull request bodies."""
import subprocess
import unittest

import pr_evidence as ev

LOG = """   Compiling fluidcraft v0.1.0
running 3 tests
test a ... ok
test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.10s

running 2 tests
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.01s
"""
FAILED = LOG + """
running 4 tests
test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.2s
"""

# A test binary that crashed (no result line of its own) after others
# passed: cargo stops there, every result line it printed says ok.
CRASHED = LOG + """
running 5 tests
thread 'main' has overflowed its stack
fatal runtime error: stack overflow
error: test failed, to rerun pass `--bin fluidcraft-gui`

Caused by:
  process didn't exit successfully: `target/debug/deps/fluidcraft_gui-0123` (signal: 6, SIGABRT: process abort signal)
"""


class Counts(unittest.TestCase):
    def test_sums_every_test_binary(self):
        self.assertEqual(ev.counts(LOG), {'binaries': 2, 'passed': 5, 'failed': 0,
                                          'ignored': 1, 'failed_binaries': 0})

    def test_a_failed_binary_makes_the_log_failed(self):
        self.assertEqual(ev.log_line('gui.log', FAILED),
                         '- `gui.log`: FAILED: 8 passed, 1 failed, 1 ignored (3 test binaries)')
        self.assertEqual(ev.log_line('test.log', LOG),
                         '- `test.log`: ok: 5 passed, 0 failed, 1 ignored (2 test binaries)')

    def test_a_crashed_binary_makes_the_log_failed(self):
        self.assertEqual(ev.log_line('gui.log', CRASHED),
                         '- `gui.log`: FAILED: 5 passed, 0 failed, 1 ignored (2 test binaries; '
                         'cargo reported an error: a test binary crashed or did not build)')
        for marker in ('error: test failed, to rerun pass `--lib`',
                       "process didn't exit successfully: `x`",
                       'error[E0425]: cannot find value `x`',
                       'error: could not compile `fluidcraft` (bin "fluidcraft-gui" test)'):
            self.assertIn('FAILED', ev.log_line('x.log', LOG + marker + '\n'), marker)

    def test_a_log_without_results_is_not_a_pass(self):
        line = ev.log_line('broken.log', 'error[E0425]: cannot find value\n')
        self.assertIn('no test results found', line)
        self.assertNotIn('ok', line.split(':', 1)[1].split('(')[0])


class Checks(unittest.TestCase):
    def fake(self, code, out):
        return lambda *a, **k: subprocess.CompletedProcess(a[0], code, out, '')

    def test_states_are_grouped(self):
        found = ev.checks(7, self.fake(0, '[{"name":"lint","state":"SUCCESS"},'
                                          '{"name":"gui","state":"PENDING"},'
                                          '{"name":"build","state":"SUCCESS"}]'))
        self.assertEqual(ev.ci_line(found), '- CI: pending: gui; success: build, lint')

    def test_pending_exit_code_still_reads_the_checks(self):
        self.assertEqual(ev.checks(7, self.fake(8, '[{"name":"gui","state":"PENDING"}]')),
                         [('gui', 'PENDING')])

    def test_gh_failures_are_unavailable_not_a_pass(self):
        def missing(*a, **k):
            raise FileNotFoundError('gh')
        for found in (ev.checks(7, self.fake(1, '')), ev.checks(7, self.fake(0, 'not json')),
                      ev.checks(7, missing)):
            self.assertIsNone(found)
            self.assertIn('unavailable', ev.ci_line(found))
        self.assertEqual(ev.ci_line([]), '- CI: no checks reported yet')


class Block(unittest.TestCase):
    def test_the_whole_block(self):
        text = ev.evidence('abc', 'origin/master', 'def', [('test.log', LOG)],
                           [('lint', 'SUCCESS')], pr=7)
        self.assertEqual(text, '## Evidence\n\n'
                         '- Head: `abc`; base: `origin/master` (merge base `def`)\n'
                         '- `test.log`: ok: 5 passed, 0 failed, 1 ignored (2 test binaries)\n'
                         '- CI: success: lint\n')

    def test_no_pr_no_ci_line(self):
        self.assertNotIn('CI', ev.evidence('abc', 'b', 'def', []))


if __name__ == '__main__':
    unittest.main()
