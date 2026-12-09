"""Start a program, check that it is still running after a few seconds, then stop it.

Used by CI to check that the AppImage starts (packaging/linux/README.md): run it
under a virtual display, for example `xvfb-run -a -s '-screen 0 1280x800x24'`.
With --screenshot it keeps a picture of the whole display (ImageMagick `import`)
taken while the program is running. Exit code 0 means it stayed up.
"""
import argparse
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

TAIL_LINES = 60


def stop(process):
    """Stop the program and everything it started (the AppImage runtime forks)."""
    for sig, wait in ((signal.SIGTERM, 10), (signal.SIGKILL, 10)):
        try:
            os.killpg(process.pid, sig)
        except ProcessLookupError:
            return
        try:
            process.wait(wait)
            return
        except subprocess.TimeoutExpired:
            continue


def tail(log):
    log.seek(0)
    lines = log.read().decode(errors='replace').splitlines()
    return '\n'.join(lines[-TAIL_LINES:])


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--seconds', type=float, default=10,
                        help='how long the program must stay up (default 10)')
    parser.add_argument('--screenshot', type=Path, help='where to keep the screenshot (PNG)')
    parser.add_argument('--import', dest='grab', default='import',
                        help='ImageMagick import program')
    parser.add_argument('command', nargs='+', help='the program and its arguments, after --')
    args = parser.parse_args(argv)

    with tempfile.TemporaryFile() as log, \
            tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as state:
        try:
            # Its recovery snapshots, which it deletes when old, are not the user's.
            environment = {**os.environ, 'XDG_STATE_HOME': state}
            process = subprocess.Popen(args.command, stdout=log, stderr=subprocess.STDOUT,
                                       stdin=subprocess.DEVNULL, start_new_session=True,
                                       env=environment)
        except OSError as error:
            print(f'check_app_starts: could not start {args.command[0]}: {error}',
                  file=sys.stderr)
            return 1
        try:
            try:
                code = process.wait(args.seconds)
            except subprocess.TimeoutExpired:
                code = None
            if code is not None:
                print(f'check_app_starts: {args.command[0]} exited with code {code} '
                      f'within {args.seconds:g} s. Its output:\n{tail(log)}', file=sys.stderr)
                return 1
            if args.screenshot:
                args.screenshot.parent.mkdir(parents=True, exist_ok=True)
                subprocess.run([args.grab, '-window', 'root', str(args.screenshot)],
                               check=True, timeout=60)
            print(f'{args.command[0]} still running after {args.seconds:g} s')
            if args.screenshot:
                print(f'screenshot: {args.screenshot}')
        finally:
            stop(process)
        print(f'Its output:\n{tail(log)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
