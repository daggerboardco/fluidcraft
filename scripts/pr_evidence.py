#!/usr/bin/env python3
"""Print an Evidence block for a pull request body: the head and base
commits, the test counts of one or more `cargo test` logs, and the pull
request's CI checks.

    cargo test 2>&1 | tee test.log
    cargo test --features gui-tests 2>&1 | tee gui.log
    python3 scripts/pr_evidence.py --log test.log --log gui.log --pr 123

Regenerate it after every push: a stale Evidence block is a review finding.
Without --pr no CI status is printed; without gh, CI is "unavailable" (never a pass).
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

RESULT = re.compile(
    r'^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; '
    r'(\d+) measured; (\d+) filtered out', re.M)


def git(*args):
    return subprocess.run(['git', *args], check=True, capture_output=True,
                          text=True).stdout.strip()


def counts(text):
    """Sums over every `test result:` line of a cargo test log: binaries,
    passed, failed, ignored. A log with no result line has binaries 0."""
    total = {'binaries': 0, 'passed': 0, 'failed': 0, 'ignored': 0, 'failed_binaries': 0}
    for status, passed, failed, ignored, _, _ in RESULT.findall(text):
        total['binaries'] += 1
        total['passed'] += int(passed)
        total['failed'] += int(failed)
        total['ignored'] += int(ignored)
        total['failed_binaries'] += status == 'FAILED'
    return total


# What cargo prints when a test binary crashed (no result line of its
# own) or a target did not compile: the result lines before it can all say
# ok, so they alone are not a pass.
CARGO_ERROR = re.compile(
    r"^error: test failed|process didn't exit successfully|^error\[E\d+\]|could not compile",
    re.M)


def log_line(name, text):
    c = counts(text)
    if c['binaries'] == 0:
        return f'- `{name}`: **no test results found** (the run did not finish or did not build)'
    crashed = CARGO_ERROR.search(text) is not None
    verdict = 'FAILED' if c['failed'] or c['failed_binaries'] or crashed else 'ok'
    note = ('; cargo reported an error: a test binary crashed or did not build'
            if crashed else '')
    return (f'- `{name}`: {verdict}: {c["passed"]} passed, {c["failed"]} failed, '
            f'{c["ignored"]} ignored ({c["binaries"]} test binaries{note})')


def checks(pr, run=subprocess.run):
    """[(name, state)] of the pull request's checks, or None when gh cannot
    say (not installed, not signed in, no such pull request)."""
    try:
        done = run(['gh', 'pr', 'checks', str(pr), '--json', 'name,state'],
                   capture_output=True, text=True)
    except OSError:
        return None
    # gh exits 8 while checks are pending; the JSON is still printed.
    if done.returncode not in (0, 8) or not done.stdout.strip():
        return None
    try:
        return [(c['name'], c['state']) for c in json.loads(done.stdout)]
    except (ValueError, KeyError, TypeError):
        return None


def ci_line(found):
    if found is None:
        return '- CI: **unavailable** (gh could not report the checks; not a pass)'
    if not found:
        return '- CI: no checks reported yet'
    states = {}
    for name, state in found:
        states.setdefault(state, []).append(name)
    parts = [f'{state.lower()}: {", ".join(sorted(names))}'
             for state, names in sorted(states.items())]
    return '- CI: ' + '; '.join(parts)


def evidence(head, base, merge_base, logs, found=None, pr=None):
    lines = ['## Evidence', '',
             f'- Head: `{head}`; base: `{base}` (merge base `{merge_base}`)']
    lines += [log_line(name, text) for name, text in logs]
    if pr is not None:
        lines.append(ci_line(found))
    return '\n'.join(lines) + '\n'


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--log', action='append', default=[], type=Path,
                        help='a cargo test log (repeatable)')
    parser.add_argument('--base', default='origin/master')
    parser.add_argument('--pr', type=int)
    args = parser.parse_args(argv)
    head = git('rev-parse', '--short=12', 'HEAD')
    merge_base = git('merge-base', 'HEAD', args.base)[:12]
    logs = [(p.name, p.read_text(encoding='utf-8', errors='replace')) for p in args.log]
    found = checks(args.pr) if args.pr is not None else None
    sys.stdout.write(evidence(head, args.base, merge_base, logs, found, args.pr))
    return 0


if __name__ == '__main__':
    sys.exit(main())
