"""The nightly install test's two decisions (docs/adr/0020, .github/workflows/nightly.yml).

    nightly.py changes --commit SHA [--github-output FILE]
    nightly.py report --commit SHA --run-url URL

`changes`: the install test runs on main every night when there are new commits. It
looks up the newest nightly run that was started by the schedule on main and passed,
and writes `test=false` to GITHUB_OUTPUT when that run was on the same commit,
`test=true` otherwise (also when no nightly run has passed yet). A failed nightly
run never counts as tested, so after a failure the test runs again each night until
it passes. A run that skipped the test passes too, but only on a commit an earlier
run tested and passed.

`report`: a failed nightly run opens or updates ONE tracking issue, found by its
title: an open one gets a comment with the run's address, else the newest closed one
is reopened and gets the comment, else a new issue is opened.

Every GitHub call goes through release_draft.GitHub (`gh`); the tests use a stand-in.
"""
import argparse
import os
from pathlib import Path
import sys
import tempfile

import release_draft as rd

WORKFLOW = 'nightly.yml'
BRANCH = 'main'
EVENT = 'schedule'
TITLE = 'The nightly install test fails on main'


def has_new_commits(github, commit):
    """(whether to run the install test, why)."""
    last = github.last_run(WORKFLOW, EVENT, BRANCH)
    if last is None:
        return True, 'no nightly run has passed yet'
    if last.get('headSha') == commit:
        return False, (f'{BRANCH} is still at {commit}, which the nightly run '
                       f'{last.get("url", last.get("databaseId"))} tested and passed')
    return True, (f'{BRANCH} moved from {last.get("headSha")}, the last commit a nightly run '
                  f'passed on, to {commit}')


def failure_text(commit, run_url):
    return f'The nightly install test failed on `{BRANCH}` at {commit}: {run_url}\n'


def issue_body(commit, run_url):
    return (failure_text(commit, run_url) + '\n'
            'The nightly workflow (`.github/workflows/nightly.yml`) runs the install test '
            f'(docs/adr/0020) on `{BRANCH}` when there are new commits. Each failed night adds '
            'a comment here with its run; a closed issue is reopened. Close it once '
            f'`{BRANCH}` passes again.\n')


def update_tracking_issue(github, title, body_text, comment_text, labels=()):
    """The ONE issue titled exactly `title`: an open one gets `comment_text` as a
    comment, else the newest closed one is reopened (and given `labels` again) and gets
    it, else a new issue is opened with `body_text` and `labels`. Returns what it did."""
    found = github.issues(title)
    opened = sorted((i for i in found if i.get('state') == 'OPEN'), key=lambda i: i['number'])
    closed = sorted((i for i in found if i.get('state') != 'OPEN'), key=lambda i: i['number'])
    with tempfile.TemporaryDirectory(prefix='fluidcraft-tracking-') as tmp:
        body = Path(tmp) / 'body.md'
        if not opened and not closed:
            body.write_text(body_text)
            return f'Opened {github.create_issue(title, body, labels)}'
        body.write_text(comment_text)
        if opened:
            tracking = opened[0]
            did = 'Commented on'
        else:
            tracking = closed[-1]
            github.reopen_issue(tracking['number'])
            if labels:
                github.add_labels(tracking['number'], labels)
            did = 'Reopened and commented on'
        github.comment_issue(tracking['number'], body)
        return f'{did} #{tracking["number"]} {tracking.get("url", "")}'.rstrip()


def report(github, commit, run_url):
    """Opens, reopens or comments on the tracking issue; returns what it did."""
    return update_tracking_issue(github, TITLE, issue_body(commit, run_url),
                                 failure_text(commit, run_url))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--gh', default='gh', help=argparse.SUPPRESS)
    parser.add_argument('--repo', default=rd.REPO)
    parser.add_argument('--github-output', type=Path,
                        default=os.environ.get('GITHUB_OUTPUT') or None)
    commands = parser.add_subparsers(dest='command', required=True)
    changes = commands.add_parser('changes', help='whether main has new commits to test')
    changes.add_argument('--commit', required=True)
    reporting = commands.add_parser('report', help='open or update the tracking issue')
    reporting.add_argument('--commit', required=True)
    reporting.add_argument('--run-url', required=True)
    # Options may come after the command too.
    for sub in (changes, reporting):
        sub.add_argument('--gh', default=argparse.SUPPRESS, help=argparse.SUPPRESS)
        sub.add_argument('--repo', default=argparse.SUPPRESS)
        sub.add_argument('--github-output', type=Path, default=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    if not rd.COMMIT.match(args.commit):
        print(f'nightly: `{args.commit}` is not a full commit SHA', file=sys.stderr)
        return 2
    github = rd.GitHub(args.gh, args.repo)
    try:
        if args.command == 'changes':
            test, why = has_new_commits(github, args.commit)
            print(f'{"Run" if test else "Skip"} the install test: {why}.')
            if args.github_output:
                with open(args.github_output, 'a') as out:
                    out.write(f'test={"true" if test else "false"}\n')
        else:
            print(report(github, args.commit, args.run_url))
    except rd.ReleaseError as e:
        print(f'nightly: {e}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
