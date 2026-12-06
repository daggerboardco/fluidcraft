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
    # Options may come after the command too.
    for sub in (changes,):
        sub.add_argument('--gh', default=argparse.SUPPRESS, help=argparse.SUPPRESS)
        sub.add_argument('--repo', default=argparse.SUPPRESS)
        sub.add_argument('--github-output', type=Path, default=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    if not rd.COMMIT.match(args.commit):
        print(f'mutants_weekly: `{args.commit}` is not a full commit SHA', file=sys.stderr)
        return 2
    github = rd.GitHub(args.gh, args.repo)
    try:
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
