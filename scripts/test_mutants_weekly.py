"""The weekly mutation test's decisions, against a stand-in gh (nothing reaches GitHub)
and throwaway git repositories: which commit the week's diff starts from, whether it
changes Rust source, and what a failed week puts in the tracking issue."""
import contextlib
import io
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

import mutants_weekly as mw
import nightly
import release_fixture as fx

RUN = 'https://github.com/example/actions/runs/7'
DAY = 24 * 3600


def run(sha, number, event='schedule', conclusion='success', branch='main',
        workflow=mw.WORKFLOW):
    return {'workflow': workflow, 'headSha': sha, 'headBranch': branch, 'event': event,
            'status': 'completed', 'conclusion': conclusion, 'databaseId': number,
            'url': f'https://github.com/example/actions/runs/{number}'}


def issue(number, title=mw.TITLE, state='OPEN', labels=()):
    return {'number': number, 'title': title, 'state': state, 'body': '', 'comments': [],
            'labels': list(labels)}


class Git:
    """A throwaway repository whose commits are dated `days_ago`."""

    def __init__(self):
        self.dir = Path(tempfile.mkdtemp(prefix='mutants-weekly-git-'))
        self.git('init', '-q', '-b', 'main')

    def git(self, *args, when=None):
        env = dict(os.environ, GIT_AUTHOR_NAME='t', GIT_AUTHOR_EMAIL='t@example.invalid',
                   GIT_COMMITTER_NAME='t', GIT_COMMITTER_EMAIL='t@example.invalid',
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM='1')
        if when is not None:
            env['GIT_AUTHOR_DATE'] = env['GIT_COMMITTER_DATE'] = f'@{int(when)} +0000'
        return subprocess.run(['git', *args], cwd=self.dir, env=env, check=True,
                              capture_output=True, text=True).stdout.strip()

    def commit(self, days_ago, path='src/lib.rs', text=None):
        file = self.dir / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text if text is not None else f'// {days_ago} {time.time_ns()}\n')
        self.git('add', path)
        self.git('commit', '-q', '-m', f'{days_ago} days ago',
                 when=time.time() - days_ago * DAY)
        return self.git('rev-parse', 'HEAD')

    def remove(self):
        shutil.rmtree(self.dir)


class Case:
    def setUp(self):
        self.out_dir = Path(tempfile.mkdtemp(prefix='mutants-weekly-out-'))
        self.addCleanup(shutil.rmtree, self.out_dir)
        self.output = self.out_dir / 'github_output'

    def repo(self, **kwargs):
        repo = fx.FakeRepo(**kwargs)
        self.addCleanup(repo.remove)
        return repo

    def tree(self):
        git = Git()
        self.addCleanup(git.remove)
        return git

    def main(self, repo, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = mw.main([*args, '--gh', str(repo.gh), '--github-output', str(self.output)])
        return code, out.getvalue() + err.getvalue()

    def outputs(self):
        if not self.output.exists():
            return {}
        return dict(line.split('=', 1) for line in self.output.read_text().splitlines())


class WeekBase(Case, unittest.TestCase):
    def changes(self, repo, git, head):
        return self.main(repo, 'changes', '--commit', head, '--tree', str(git.dir))

    def test_the_base_is_the_commit_of_the_last_passed_weekly_run(self):
        git = self.tree()
        old = git.commit(20)
        tested = git.commit(9)
        head = git.commit(1)
        repo = self.repo(runs=[run(tested, 9), run(old, 8)])
        code, out = self.changes(repo, git, head)
        self.assertEqual(code, 0, out)
        self.assertEqual(self.outputs(), {'base': tested, 'mutate': 'true'})
        self.assertIn('https://github.com/example/actions/runs/9', out)

    def test_without_a_passed_weekly_run_the_base_is_main_a_week_ago(self):
        git = self.tree()
        git.commit(20)
        week_ago = git.commit(8)
        git.commit(3)
        head = git.commit(1)
        code, out = self.changes(self.repo(), git, head)
        self.assertEqual(code, 0, out)
        self.assertEqual(self.outputs(), {'base': week_ago, 'mutate': 'true'})
        self.assertIn('no weekly run has passed yet', out)

    def test_failed_manual_and_other_branch_runs_do_not_move_the_base(self):
        """A failed week leaves the base where it was, so its survivors are found again
        the next week until a run passes; a run started by hand or on another branch
        never counts."""
        git = self.tree()
        tested = git.commit(15)
        failed = git.commit(6)
        head = git.commit(1)
        repo = self.repo(runs=[run(head, 13, event='workflow_dispatch'),
                               run(head, 12, branch='other'),
                               run(failed, 11, conclusion='failure'),
                               run(head, 10, workflow=nightly.WORKFLOW),
                               run(tested, 9)])
        self.changes(repo, git, head)
        self.assertEqual(self.outputs()['base'], tested)
        self.assertIn(f'--workflow {mw.WORKFLOW} --event schedule --branch main '
                      '--status success', repo.calls()[0])

    def test_main_unchanged_since_the_base_mutates_nothing(self):
        git = self.tree()
        head = git.commit(10)
        code, out = self.changes(self.repo(runs=[run(head, 9)]), git, head)
        self.assertEqual(code, 0, out)
        self.assertEqual(self.outputs(), {'base': head, 'mutate': 'false'})

    def test_a_week_without_rust_source_changes_mutates_nothing(self):
        git = self.tree()
        tested = git.commit(10)
        git.commit(5, path='docs/notes.md')
        head = git.commit(2, path='src/lib.rs.orig')
        code, out = self.changes(self.repo(runs=[run(tested, 9)]), git, head)
        self.assertEqual(code, 0, out)
        self.assertEqual(self.outputs(), {'base': tested, 'mutate': 'false'})
        self.assertIn('no Rust source', out)

    def test_any_changed_rust_file_is_mutated(self):
        """cargo-mutants decides which of them it mutates (.cargo/mutants.toml)."""
        git = self.tree()
        tested = git.commit(10)
        head = git.commit(2, path='tests/cli.rs')
        self.changes(self.repo(runs=[run(tested, 9)]), git, head)
        self.assertEqual(self.outputs()['mutate'], 'true')

    def test_a_base_no_longer_in_the_history_falls_back_to_a_week_ago(self):
        """After a rewrite of main the last tested commit may be gone or unrelated."""
        git = self.tree()
        week_ago = git.commit(8)
        head = git.commit(1)
        gone = 'd' * 40
        code, out = self.changes(self.repo(runs=[run(gone, 9)]), git, head)
        self.assertEqual(code, 0, out)
        self.assertEqual(self.outputs()['base'], week_ago)
        self.assertIn(gone, out)

    def test_a_main_younger_than_a_week_starts_from_its_first_commit(self):
        git = self.tree()
        first = git.commit(3)
        head = git.commit(1)
        self.changes(self.repo(), git, head)
        self.assertEqual(self.outputs(), {'base': first, 'mutate': 'true'})

    def test_a_gh_failure_fails_the_decision(self):
        git = self.tree()
        head = git.commit(1)
        repo = self.repo()
        (repo.state / 'settings.json').write_text('not json')
        code, out = self.changes(repo, git, head)
        self.assertEqual(code, 1, out)
        self.assertIn('listing the runs of mutants.yml failed', out)
        self.assertEqual(self.outputs(), {})

    def test_only_a_full_commit_is_taken(self):
        git = self.tree()
        git.commit(1)
        code, out = self.changes(self.repo(), git, 'main')
        self.assertEqual(code, 2)
        self.assertEqual(self.outputs(), {})


HEAD = 'a' * 40
BASE = 'b' * 40


class TrackingIssue(Case, unittest.TestCase):
    def shards(self, **files):
        """Downloaded shard artifacts: files={'0/missed.txt': text, ...}."""
        reports = self.out_dir / 'reports'
        reports.mkdir(exist_ok=True)
        for name, text in files.items():
            shard, _, file = name.partition('/')
            path = reports / f'mutants.out-shard-{shard}' / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return reports

    def report(self, repo, reports=None, base=BASE):
        args = ['report', '--commit', HEAD, '--run-url', RUN]
        if base:
            args += ['--base', base]
        if reports is not None:
            args += ['--reports', str(reports)]
        return self.main(repo, *args)

    def test_the_first_failure_opens_the_issue_with_the_survivors(self):
        repo = self.repo()
        reports = self.shards(**{
            '0/missed.txt': 'src/grid.rs:58:29: replace < with <= in three_meshes\n',
            '2/missed.txt': ('src/a.rs:7:5: replace f -> bool with true\n'
                             'src/a.rs:12:9: delete ! in g\n'),
            '3/timeout.txt': 'src/loop.rs:40:13: replace += with -= in solve\n',
            '1/caught.txt': 'src/a.rs:3:1: replace h with ()\n'})
        code, out = self.report(repo, reports)
        self.assertEqual(code, 0, out)
        [opened] = repo.issues()
        self.assertEqual(opened['title'], mw.TITLE)
        self.assertEqual(opened['labels'], ['ready-for-agent', 'bug'])
        body = opened['body']
        for text in (RUN, HEAD, BASE,
                     '- `src/a.rs:7`: replace f -> bool with true',
                     '- `src/a.rs:12`: delete ! in g',
                     '- `src/grid.rs:58`: replace < with <= in three_meshes',
                     '- `src/loop.rs:40`: replace += with -= in solve'):
            self.assertIn(text, body)
        self.assertNotIn('replace h with ()', body, 'caught mutants are not listed')
        missed, timed_out = body.split('timed out', 1)
        self.assertIn('src/grid.rs', missed)
        self.assertNotIn('src/loop.rs', missed, 'a timeout is not a survivor')
        self.assertLess(body.index('src/a.rs:7`'), body.index('src/a.rs:12`'),
                        'sorted by file, then line')
        self.assertIn('Opened https://github.com/R/issues/1', out)

    def test_a_mutant_listed_by_two_shards_is_listed_once(self):
        line = 'src/a.rs:7:5: replace f -> bool with true\n'
        repo = self.repo()
        self.report(repo, self.shards(**{'0/missed.txt': line, '1/missed.txt': line}))
        self.assertEqual(repo.issues()[0]['body'].count('replace f -> bool'), 1)

    def test_a_later_failure_comments_its_list_on_the_open_issue(self):
        repo = self.repo(issues=[issue(4, labels=['bug'])])
        reports = self.shards(**{'0/missed.txt': 'src/a.rs:7:5: delete ! in g\n'})
        code, out = self.report(repo, reports)
        self.assertEqual(code, 0, out)
        [tracking] = repo.issues()
        [comment] = tracking['comments']
        for text in (RUN, HEAD, BASE, '- `src/a.rs:7`: delete ! in g'):
            self.assertIn(text, comment)
        self.assertFalse([c for c in repo.calls() if 'issue create' in c])

    def test_a_closed_issue_is_reopened_ready_for_an_agent_again(self):
        repo = self.repo(issues=[issue(3, state='CLOSED'),
                                 issue(8, state='CLOSED', labels=['bug'])])
        code, out = self.report(repo, self.shards(**{'0/missed.txt': 'src/a.rs:1:1: x\n'}))
        self.assertEqual(code, 0, out)
        older, newest = repo.issues()
        self.assertEqual(newest['state'], 'OPEN')
        self.assertEqual(sorted(newest['labels']), ['bug', 'ready-for-agent'])
        self.assertEqual(len(newest['comments']), 1)
        self.assertEqual(older['state'], 'CLOSED', 'only the newest is reopened')

    def test_a_failure_without_any_mutant_list_still_reports_the_run(self):
        """The base decision, the build or the baseline tests failed: no verdict."""
        repo = self.repo()
        code, out = self.report(repo, reports=None, base='')
        self.assertEqual(code, 0, out)
        body = repo.issues()[0]['body']
        self.assertIn(RUN, body)
        self.assertIn('No mutant was reported as missed or timed out', body)

    def test_a_long_list_is_cut_to_fit_an_issue(self):
        lines = ''.join(f'src/a.rs:{n}:1: replace f with {n}\n' for n in range(1, 2001))
        repo = self.repo()
        self.report(repo, self.shards(**{'0/missed.txt': lines}))
        body = repo.issues()[0]['body']
        self.assertLess(len(body), 60000)
        self.assertIn('src/a.rs:1`', body)
        self.assertIn(f'and {2000 - mw.LISTED} more', body)
        self.assertIn('mutants.out-shard-', body, 'says where the rest is')

    def test_long_mutant_names_still_fit_an_issue(self):
        long = 'replace ' + 'very_long_generic_name<' * 40 + 'T>'
        lines = ''.join(f'src/{"deep/" * 20}a.rs:{n}:1: {long}\n' for n in range(1, 400))
        timeouts = ''.join(f'src/b.rs:{n}:1: {long}\n' for n in range(1, 400))
        repo = self.repo()
        self.report(repo, self.shards(**{'0/missed.txt': lines, '1/timeout.txt': timeouts}))
        body = repo.issues()[0]['body']
        self.assertLess(len(body), 60000)
        self.assertIn('mutants.out-shard-', body, 'says where the rest is')
        self.assertIn('Fix this in a normal pull request', body, 'keeps the instructions')

    def test_a_failure_to_reach_issues_fails_the_report(self):
        code, out = self.report(self.repo(fail_issues=True))
        self.assertEqual(code, 1)
        self.assertIn('HTTP 502', out)


if __name__ == '__main__':
    unittest.main()
