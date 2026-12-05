"""The install test's solve, against a stand-in AppImage whose command-line
program plays Set up solver and the example build from a script of outcomes."""
import contextlib
import io
import json
from pathlib import Path
import stat
import tempfile
import unittest
import unittest.mock

import install_solve

# The stand-in AppImage: `--appimage-extract usr/bin/fluidcraft` writes the
# stand-in program into ./squashfs-root, as the AppImage runtime does.
APPIMAGE = '''#!/usr/bin/env python3
import os, sys
from pathlib import Path
assert sys.argv[1:] == ['--appimage-extract', 'usr/bin/fluidcraft'], sys.argv
target = Path('squashfs-root/usr/bin/fluidcraft')
target.parent.mkdir(parents=True)
target.write_text(open(os.environ['STAND_IN_CLI']).read())
target.chmod(0o755)
'''

# The stand-in program. STATE holds: `setups` (exit statuses of successive
# Set up solver runs), `ready` (exists once the solver is set up), `measured`
# (the build's reference quantities) and `build` (the build's exit status).
CLI = '''#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
state = Path(os.environ['STAND_IN_STATE'])
with open(state / 'log', 'a') as log:
    log.write(' '.join(sys.argv[1:]) + '\\n')
args = sys.argv[1:]
if args == ['setup-solver', '--status']:
    sys.exit(0 if (state / 'ready').exists() else 1)
if args == ['setup-solver', '--admin', 'sudo']:
    codes = json.loads((state / 'setups').read_text())
    code = codes.pop(0)
    (state / 'setups').write_text(json.dumps(codes))
    if code == 0:
        (state / 'ready').touch()
    sys.exit(code)
if args[:2] == ['example', 'build']:
    out = Path(args[args.index('--out') + 1])
    code = int((state / 'build').read_text())
    out.mkdir()
    measured = json.loads((state / 'measured').read_text())
    (out / 'reference.json').write_text(json.dumps({
        'openfoam_version': '14', 'cells': 250346, 'ranks': 1, 'end_time': '7.86',
        'measured': measured, 'failures': json.loads((state / 'failures').read_text())}))
    sys.exit(code)
sys.exit(f'unexpected arguments: {args}')
'''

STATED = {
    'pressure_drop': {'value': 0.01957, 'relative_tolerance': 0.03},
    'outlet_mean_velocity': {'value': 0.1003, 'relative_tolerance': 0.01},
    'midplane_max_speed': {'value': 0.1850, 'relative_tolerance': 0.03},
}
GOOD = {'pressure_drop': 0.019582, 'outlet_mean_velocity': 0.100259,
        'midplane_max_speed': 0.184954}


def executable(path, text):
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


class Solve(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.state = self.dir / 'state'
        self.state.mkdir()
        self.appimage = executable(self.dir / 'Fluidcraft.AppImage', APPIMAGE)
        cli = self.dir / 'cli'
        cli.write_text(CLI)
        self.example = self.dir / 'pipe'
        self.example.mkdir()
        (self.example / 'example.json').write_text(json.dumps({'reference': STATED}))
        self.env = unittest.mock.patch.dict(
            'os.environ', STAND_IN_CLI=str(cli), STAND_IN_STATE=str(self.state))
        self.env.start()
        self.addCleanup(self.env.stop)
        self.given(setups=[0], measured=GOOD, build=0, failures=[])

    def given(self, **state):
        for name, value in state.items():
            (self.state / name).write_text(json.dumps(value))

    def solve(self, *extra):
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = install_solve.main([
                '--appimage', str(self.appimage), '--example', str(self.example),
                '--solidcraft', str(self.dir / 'solidcraft-cli'),
                '--work', str(self.dir / 'work'), '--wait', '0', *extra])
        return code, stdout.getvalue(), stderr.getvalue()

    def log(self):
        return (self.state / 'log').read_text().splitlines()

    def test_a_clean_system_is_set_up_solved_and_checked(self):
        code, out, err = self.solve()
        self.assertEqual(code, 0, out + err)
        self.assertEqual(self.log(), [
            'setup-solver --status',
            'setup-solver --admin sudo',
            'setup-solver --status',
            f'example build {self.example.resolve()} --out {(self.dir / "work/My Studies/pipe").resolve()} '
            f'--ranks 1 --solidcraft {(self.dir / "solidcraft-cli").resolve()}',
        ])
        self.assertIn('PASS  the result is within the stated tolerances', out)
        self.assertIn('PASS  pressure_drop: 0.019582 (stated 0.01957 ± 3 %', out)

    def test_the_case_is_built_under_a_folder_with_a_space(self):
        # OpenFOAM refuses a path with a space unless the app allows it
        # (docs/adr/0024); users' folders often have one.
        code, out, err = self.solve()
        self.assertEqual(code, 0, out + err)
        build = next(line for line in self.log() if line.startswith('example build'))
        built = Path(build.split(' --out ')[1].split(' --ranks ')[0])
        self.assertIn(' ', str(built.relative_to((self.dir / 'work').resolve())))
        self.assertTrue((built / 'reference.json').is_file())

    def test_the_rank_count_can_be_given(self):
        code, out, err = self.solve('--ranks', '4')
        self.assertEqual(code, 0, out + err)
        self.assertIn('--ranks 4 ', self.log()[-1])
        self.assertIn('mesh and solve pipe on 4 ranks', out)

    def test_a_failed_download_is_tried_again(self):
        self.given(setups=[75, 75, 0])
        code, out, err = self.solve()
        self.assertEqual(code, 0, out + err)
        self.assertEqual(self.log().count('setup-solver --admin sudo'), 3)
        self.assertIn('could not download (attempt 1 of 3); trying again', out)

    def test_a_download_that_fails_every_time_fails_the_test(self):
        self.given(setups=[75, 75, 75, 0])
        code, _, err = self.solve()
        self.assertEqual(code, 1)
        self.assertEqual(self.log().count('setup-solver --admin sudo'), 3)
        self.assertIn('could not download on any of 3 attempts', err)
        self.assertFalse(any(line.startswith('example') for line in self.log()))

    def test_any_other_setup_failure_is_not_tried_again(self):
        self.given(setups=[1, 0])
        code, _, err = self.solve()
        self.assertEqual(code, 1)
        self.assertEqual(self.log().count('setup-solver --admin sudo'), 1)
        self.assertIn('not a download failure', err)

    def test_a_system_that_already_has_the_solver_is_not_clean(self):
        (self.state / 'ready').touch()
        code, _, err = self.solve()
        self.assertEqual(code, 1)
        self.assertEqual(self.log(), ['setup-solver --status'])
        self.assertIn('not a clean system', err)

    def test_a_setup_the_app_then_cant_find_fails(self):
        executable(self.dir / 'cli', CLI.replace("(state / 'ready').touch()", 'pass'))
        code, _, err = self.solve()
        self.assertEqual(code, 1)
        self.assertIn('finds no supported OpenFOAM', err)

    def test_a_failed_build_fails(self):
        self.given(build=1)
        code, _, err = self.solve()
        self.assertEqual(code, 1)
        self.assertIn('meshing and solving pipe failed (exit 1)', err)

    def test_a_result_outside_a_stated_tolerance_fails(self):
        # The build checks too; this check reads the example's own numbers.
        self.given(measured=dict(GOOD, outlet_mean_velocity=0.1003 * 1.0101))
        code, out, err = self.solve()
        self.assertEqual(code, 1)
        self.assertIn('FAIL  outlet_mean_velocity', out)
        self.assertIn('outside the stated tolerances', err)

    def test_a_result_at_a_stated_tolerance_passes(self):
        self.given(measured=dict(GOOD, midplane_max_speed=0.1850 * 0.9701))
        code, out, err = self.solve()
        self.assertEqual(code, 0, out + err)

    def test_failures_the_build_reported_fail(self):
        self.given(failures=['pressure drop differs from the reference'])
        code, _, err = self.solve()
        self.assertEqual(code, 1)
        self.assertIn('pressure drop differs from the reference', err)

    def test_an_appimage_that_cant_be_extracted_fails(self):
        executable(self.appimage, '#!/bin/sh\necho "not an AppImage" >&2\nexit 1\n')
        code, _, err = self.solve()
        self.assertEqual(code, 1)
        self.assertIn('--appimage-extract did not give usr/bin/fluidcraft', err)
        self.assertIn('not an AppImage', err)

    def test_an_installed_program_is_used_as_it_is(self):
        # Arch: the package installs the program; no AppImage to extract.
        program = executable(self.dir / 'fluidcraft', CLI)
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = install_solve.main([
                '--program', str(program), '--example', str(self.example),
                '--solidcraft', str(self.dir / 'solidcraft-cli'),
                '--work', str(self.dir / 'work'), '--wait', '0'])
        self.assertEqual(code, 0, stdout.getvalue() + stderr.getvalue())
        self.assertEqual(self.log()[:3], [
            'setup-solver --status', 'setup-solver --admin sudo', 'setup-solver --status'])
        self.assertIn('PASS  the result is within the stated tolerances', stdout.getvalue())

    def test_one_program_is_given(self):
        for args in ([], ['--appimage', str(self.appimage), '--program', str(self.appimage)]):
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                install_solve.main([*args, '--example', str(self.example),
                                    '--solidcraft', 'x', '--work', str(self.dir / 'work')])

    def test_without_a_case_it_only_sets_up_the_solver(self):
        # The release's pipe verification job: Set up solver, then its own tests.
        program = executable(self.dir / 'fluidcraft', CLI)
        self.given(setups=[75, 0])
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = install_solve.main(['--program', str(program), '--wait', '0'])
        self.assertEqual(code, 0, stdout.getvalue() + stderr.getvalue())
        self.assertEqual(self.log(), [
            'setup-solver --status', 'setup-solver --admin sudo', 'setup-solver --admin sudo',
            'setup-solver --status'])
        self.assertIn('PASS  the app finds the solver', stdout.getvalue())
        self.assertNotIn('mesh and solve', stdout.getvalue())

    def test_a_case_needs_the_converter_and_a_work_folder(self):
        for missing in ('--solidcraft', '--work'):
            args = {'--example': str(self.example), '--solidcraft': 'x',
                    '--work': str(self.dir / 'work')}
            del args[missing]
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()) as err:
                install_solve.main(['--appimage', str(self.appimage),
                                    *[x for pair in args.items() for x in pair]])
            self.assertIn(missing, err.getvalue())
        self.assertEqual(self.log() if (self.state / 'log').exists() else [], [])

    def test_an_existing_work_folder_is_refused(self):
        (self.dir / 'work').mkdir()
        code, _, err = self.solve()
        self.assertEqual(code, 2)
        self.assertIn('use a new folder', err)


if __name__ == '__main__':
    unittest.main()
