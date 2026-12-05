"""The install test's solve (docs/adr/0020): with the installed app, set up the
solver and solve a small test case, then check its result.

    python3 install_solve.py --appimage ~/Applications/Fluidcraft.AppImage \\
        --example tests/fixtures/install-pipe --solidcraft solidcraft-cli --work solve

Everything runs through the installed app's own command-line program, the
same code the app runs when the user clicks: `usr/bin/fluidcraft` inside the
AppImage (--appimage), or the installed program itself where a package put
it on the system (--program, as on Arch):
  1. `fluidcraft setup-solver --status` must say the solver is missing (a
     clean system);
  2. `fluidcraft setup-solver --admin sudo` installs it: Set up solver, with
     `sudo -n` in place of the password prompt. A failed download (exit
     status 75: openfoam.org's server or the network) is tried again, up to
     --attempts times, --wait seconds apart; any other failure stops the test;
  3. `fluidcraft setup-solver --status` must now say the solver is ready;
  4. `fluidcraft example build <case> --ranks N` meshes and solves the case
     (an example definition; the install test's is tests/fixtures/install-pipe,
     the pipe on a coarse mesh) on --ranks ranks (default one) in the OpenFOAM
     the app finds, and checks that it is steady and within its ranges. The
     case is built in --work under `My Studies`, a folder with a space, as
     users' folders often have: OpenFOAM refuses such a path unless the app
     allows it (docs/adr/0024);
  5. the result (reference.json) is checked here again against the case's
     stated tolerances (example.json's `reference`).

`--solidcraft` is the STEP converter the case's faces are read with; the
app doesn't ship it (licensing.md). Without --example only steps 1 to 3 run:
the release's pipe verification job sets up the solver this way, then runs
its own tests in the OpenFOAM it installed.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

TRY_AGAIN = 75  # fluidcraft's exit status for a failed download (cli::EXIT_TRY_AGAIN)
# The folder in --work the case is built in: with a space (docs/adr/0024).
STUDIES = 'My Studies'
QUANTITIES = ('pressure_drop', 'outlet_mean_velocity', 'midplane_max_speed')


class Failed(Exception):
    """What the test found wrong."""


def extract_cli(appimage, into):
    """The installed AppImage's command-line program, extracted with the
    AppImage runtime's own --appimage-extract (no FUSE needed)."""
    run = subprocess.run([str(appimage), '--appimage-extract', 'usr/bin/fluidcraft'],
                         cwd=into, capture_output=True, text=True, timeout=600)
    program = Path(into) / 'squashfs-root' / 'usr' / 'bin' / 'fluidcraft'
    if run.returncode != 0 or not program.is_file():
        raise Failed(f'{appimage} --appimage-extract did not give usr/bin/fluidcraft '
                     f'(exit {run.returncode}): {run.stderr.strip()}')
    return program


def fluidcraft(program, *args, timeout):
    """Runs the program with its output shown as it comes; returns the exit status."""
    print(f'$ fluidcraft {" ".join(map(str, args))}', flush=True)
    started = time.monotonic()
    try:
        code = subprocess.run([str(program), *map(str, args)], stdin=subprocess.DEVNULL,
                              timeout=timeout).returncode
    except subprocess.TimeoutExpired:
        raise Failed(f'fluidcraft {args[0]} took longer than {timeout} s') from None
    print(f'  (exit {code} after {time.monotonic() - started:.0f} s)', flush=True)
    return code


def set_up_solver(program, attempts, wait):
    for attempt in range(1, attempts + 1):
        code = fluidcraft(program, 'setup-solver', '--admin', 'sudo', timeout=3600)
        if code == 0:
            return
        if code != TRY_AGAIN:
            raise Failed(f'Set up solver failed (exit {code}); not a download failure, '
                         'so it was not tried again')
        if attempt < attempts:
            print(f'Set up solver could not download (attempt {attempt} of {attempts}); '
                  f'trying again in {wait} s', flush=True)
            time.sleep(wait)
    raise Failed(f'Set up solver could not download on any of {attempts} attempts '
                 '(openfoam.org or the network)')


def check_result(example, built):
    """Each reference quantity against the case's stated tolerance."""
    stated = json.loads((Path(example) / 'example.json').read_text())['reference']
    report_path = Path(built) / 'reference.json'
    if not report_path.is_file():
        raise Failed(f'the build wrote no {report_path}')
    report = json.loads(report_path.read_text())
    print(f'Solved with OpenFOAM {report["openfoam_version"]}: {report["cells"]} cells, '
          f'{report["ranks"]} rank(s), end time {report["end_time"]} s')
    wrong = []
    for name in QUANTITIES:
        value, tolerance = stated[name]['value'], stated[name]['relative_tolerance']
        measured = report['measured'][name]
        off = abs(measured - value) / abs(value)
        ok = off <= tolerance
        print(f'{"PASS" if ok else "FAIL"}  {name}: {measured:.6g} '
              f'(stated {value:.6g} ± {100 * tolerance:g} %, off by {100 * off:.2f} %)')
        if not ok:
            wrong.append(name)
    if wrong or report['failures']:
        raise Failed('the result is outside the stated tolerances: '
                     + '; '.join(report['failures'] or wrong))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    installed = parser.add_mutually_exclusive_group(required=True)
    installed.add_argument('--appimage', type=Path, help='the installed AppImage')
    installed.add_argument('--program', type=Path,
                           help="the installed command-line program (a package's /usr/bin/fluidcraft)")
    parser.add_argument('--example', type=Path,
                        help='the case: an example definition directory (without it, only '
                             'Set up solver runs)')
    parser.add_argument('--solidcraft', type=Path, help='the STEP converter (with --example)')
    parser.add_argument('--work', type=Path, help='a new folder for the build (with --example)')
    parser.add_argument('--ranks', type=int, default=1, help='ranks of the solve')
    parser.add_argument('--attempts', type=int, default=3, help='tries of a failed download')
    parser.add_argument('--wait', type=float, default=120, help='seconds between tries')
    parser.add_argument('--timeout', type=float, default=15 * 60,
                        help='longest the build may take, in seconds')
    args = parser.parse_args(argv)
    if args.example:
        for name in ('solidcraft', 'work'):
            if getattr(args, name) is None:
                parser.error(f'--example needs --{name}')
    if args.example and args.work.exists():
        print(f'install_solve: {args.work} exists; use a new folder', file=sys.stderr)
        return 2
    if args.example:
        built = args.work / STUDIES / args.example.name
        built.parent.mkdir(parents=True)
    timings = {}

    def step(name, action):
        print(f'== {name}', flush=True)
        started = time.monotonic()
        action()
        timings[name] = time.monotonic() - started
        print(f'PASS  {name}', flush=True)

    with tempfile.TemporaryDirectory() as tmp:
        try:
            program = (args.program.resolve() if args.program
                       else extract_cli(args.appimage.resolve(), tmp))

            def missing():
                if fluidcraft(program, 'setup-solver', '--status', timeout=120) == 0:
                    raise Failed('a supported OpenFOAM is already there: not a clean system')

            def ready():
                if fluidcraft(program, 'setup-solver', '--status', timeout=120) != 0:
                    raise Failed('Set up solver finished, but the app finds no supported OpenFOAM')

            def solve():
                code = fluidcraft(program, 'example', 'build', args.example.resolve(),
                                  '--out', built.resolve(), '--ranks', args.ranks,
                                  '--solidcraft', args.solidcraft.resolve(),
                                  timeout=args.timeout)
                if code != 0:
                    raise Failed(f'meshing and solving {args.example.name} failed (exit {code})')

            step('no solver yet', missing)
            step('Set up solver', lambda: set_up_solver(program, args.attempts, args.wait))
            step('the app finds the solver', ready)
            if not args.example:
                return 0
            ranks = 'one rank' if args.ranks == 1 else f'{args.ranks} ranks'
            step(f'mesh and solve {args.example.name} on {ranks}', solve)
            step('the result is within the stated tolerances',
                 lambda: check_result(args.example, built))
        except Failed as failure:
            print(f'FAIL  {failure}', file=sys.stderr)
            return 1
        finally:
            for name, seconds in timings.items():
                print(f'  {seconds:7.0f} s  {name}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
