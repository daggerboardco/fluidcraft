"""The weekly mutation test's two decisions (CONTRIBUTING.md, "Mutation testing";
.github/workflows/mutants.yml).

    mutants_weekly.py changes --commit SHA [--tree DIR] [--github-output FILE]
    mutants_weekly.py report --commit SHA --run-url URL [--base SHA] [--reports DIR]

`changes`: the week's mutants are those in the code main changed since the base: the
commit of the newest weekly run that was started by the schedule on main and passed,
or, when there is none (or its commit is no longer in main's history), the commit main
pointed at a week before. It writes `base=<sha>` and `mutate=true|false` (whether any
Rust source file changed since the base) to GITHUB_OUTPUT. A failed weekly run never
moves the base, so the mutants it found are found again every week until a run passes.

`report`: a failed weekly run opens or updates ONE tracking issue, found by its title
(nightly.update_tracking_issue): the mutants no test caught and those whose tests
timed out, read from the shards' mutants.out folders under --reports, with the run's
address.

Every GitHub call goes through release_draft.GitHub (`gh`); the tests use a stand-in.
"""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import time

import nightly
import release_draft as rd

WORKFLOW = 'mutants.yml'
BRANCH = 'main'
EVENT = 'schedule'
WEEK = 7 * 24 * 3600
TITLE = 'Weekly mutation testing finds untested code on main'
LABELS = ('ready-for-agent', 'bug')
# Mutants listed per kind; the rest are in the run's artifacts. An issue or comment
# holds 65536 characters, so each list is also cut at LIST_CHARACTERS.
LISTED = 150
LIST_CHARACTERS = 25000


class GitError(Exception):
    pass


def git(tree, *args):
    done = subprocess.run(['git', *args], cwd=tree, capture_output=True, text=True)
    if done.returncode != 0:
        raise GitError(f'git {" ".join(args)} failed: {done.stderr.strip()}')
    return done.stdout.strip()


def in_history(tree, base, commit):
    """Whether `base` is a commit that `commit` descends from (or is)."""
    return subprocess.run(['git', 'merge-base', '--is-ancestor', base, commit], cwd=tree,
                          capture_output=True).returncode == 0


def week_ago(tree, commit, now=None):
    """The commit main pointed at a week ago (along its first parents), or its first
    commit when main is younger than that."""
    before = int((time.time() if now is None else now) - WEEK)
    found = git(tree, 'rev-list', '-1', '--first-parent', f'--before=@{before}', commit)
    if found:
        return found, 'the commit main pointed at a week ago'
    first = git(tree, 'rev-list', '--first-parent', '--max-parents=0', commit).split()
    return first[-1], 'main is younger than a week: its first commit'


def week_base(github, tree, commit):
    """(base commit, why)."""
    last = github.last_run(WORKFLOW, EVENT, BRANCH)
    if last is None:
        base, what = week_ago(tree, commit)
        return base, f'no weekly run has passed yet; {what}'
    tested = last.get('headSha', '')
    where = last.get('url', last.get('databaseId'))
    if rd.COMMIT.match(tested) and in_history(tree, tested, commit):
        return tested, f'the commit the weekly run {where} passed on'
    base, what = week_ago(tree, commit)
    return base, (f'{tested}, which the weekly run {where} passed on, is not in the '
                  f'history of {commit}; {what}')


def rust_changed(tree, base, commit):
    """The Rust source files changed between `base` and `commit`."""
    names = git(tree, 'diff', '--name-only', f'{base}...{commit}', '--', '*.rs')
    return [n for n in names.splitlines() if n]


def mutants(reports, name):
    """The (file, line, mutation) listed in every `name` (missed.txt, timeout.txt) under
    the downloaded shard artifacts, once each, by file and line. cargo-mutants writes
    one mutant a line: `src/a.rs:7:5: replace f -> bool with true`."""
    found = set()
    for path in sorted(Path(reports).rglob(name)) if reports else ():
        if any(part.endswith('.old') for part in path.parts):
            continue
        for line in path.read_text(errors='replace').splitlines():
            file, _, rest = line.strip().partition(':')
            number, _, rest = rest.partition(':')
            _column, _, mutation = rest.partition(':')
            if file and number.isdigit() and mutation.strip():
                found.add((file, int(number), mutation.strip()))
            elif line.strip():
                found.add((line.strip(), 0, ''))
    return sorted(found)


def listing(heading, found):
    if not found:
        return ''
    lines, size = [], 0
    for file, number, mutation in found[:LISTED]:
        line = f'- `{file}:{number}`: {mutation}' if number else f'- `{file}`'
        if size + len(line) + 1 > LIST_CHARACTERS:
            break
        lines.append(line)
        size += len(line) + 1
    if len(found) > len(lines):
        lines.append(f'- and {len(found) - len(lines)} more: see the run\'s '
                     '`mutants.out-shard-*` artifacts.')
    return f'{heading} ({len(found)}):\n\n' + '\n'.join(lines) + '\n\n'


def failure_text(commit, base, run_url, reports):
    missed = mutants(reports, 'missed.txt')
    timed_out = mutants(reports, 'timeout.txt')
    since = f' in the code changed since {base}' if base else ''
    text = (f'The weekly mutation test failed on `{BRANCH}` at {commit}{since}: {run_url}\n\n'
            + listing('Mutants no test caught', missed)
            + listing('Mutants whose tests timed out (not survivors: probably an endless '
                      'loop, or a timeout too low)', timed_out))
    if not missed and not timed_out:
        text += ('No mutant was reported as missed or timed out: the run failed before a '
                 'verdict (the base decision, the build, the tests failing without any '
                 'mutation, or a shard stopped by its time limit). Its log says which.\n')
    return text


def issue_body(commit, base, run_url, reports):
    return (failure_text(commit, base, run_url, reports) + '\n'
            'The weekly workflow (`.github/workflows/mutants.yml`) runs cargo-mutants on the '
            f'code `{BRANCH}` changed since the last weekly run that passed. Fix this in a '
            'normal pull request: add the test that catches each missed mutant, or a '
            'justified `exclude_re` in `.cargo/mutants.toml` (CONTRIBUTING.md, "Mutation '
            'testing"). A failed week leaves its base where it was, so these mutants are '
            'reported again each week, as a comment here, until a weekly run passes; a '
            'closed issue is reopened. Close it once they are fixed.\n')


def report(github, commit, base, run_url, reports):
    """Opens, reopens or comments on the tracking issue; returns what it did."""
    return nightly.update_tracking_issue(
        github, TITLE, issue_body(commit, base, run_url, reports),
        failure_text(commit, base, run_url, reports), LABELS)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--gh', default='gh', help=argparse.SUPPRESS)
    parser.add_argument('--repo', default=rd.REPO)
    parser.add_argument('--github-output', type=Path,
                        default=os.environ.get('GITHUB_OUTPUT') or None)
    commands = parser.add_subparsers(dest='command', required=True)
    changes = commands.add_parser('changes', help="the week's base and whether to mutate")
    changes.add_argument('--commit', required=True)
    changes.add_argument('--tree', type=Path, default=Path('.'),
                         help='a checkout of main with its history (default: here)')
    reporting = commands.add_parser('report', help='open or update the tracking issue')
    reporting.add_argument('--commit', required=True)
    reporting.add_argument('--run-url', required=True)
    reporting.add_argument('--base', default='', help="the week's base, when it was decided")
    reporting.add_argument('--reports', type=Path,
                           help='the downloaded mutants.out-shard-* artifacts')
    # Options may come after the command too.
    for sub in (changes, reporting):
        sub.add_argument('--gh', default=argparse.SUPPRESS, help=argparse.SUPPRESS)
        sub.add_argument('--repo', default=argparse.SUPPRESS)
        sub.add_argument('--github-output', type=Path, default=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    if not rd.COMMIT.match(args.commit):
        print(f'mutants_weekly: `{args.commit}` is not a full commit SHA', file=sys.stderr)
        return 2
    github = rd.GitHub(args.gh, args.repo)
    try:
        if args.command == 'report':
            print(report(github, args.commit, args.base, args.run_url, args.reports))
            return 0
        base, why = week_base(github, args.tree, args.commit)
        changed = rust_changed(args.tree, base, args.commit)
        if changed:
            print(f'Mutate the {len(changed)} Rust source files changed since {base} ({why}).')
        else:
            print(f'Nothing to mutate: no Rust source changed since {base} ({why}).')
        if args.github_output:
            with open(args.github_output, 'a') as out:
                out.write(f'base={base}\nmutate={"true" if changed else "false"}\n')
    except (rd.ReleaseError, GitError) as e:
        print(f'mutants_weekly: {e}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
