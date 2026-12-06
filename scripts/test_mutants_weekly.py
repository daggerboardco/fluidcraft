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


if __name__ == '__main__':
    unittest.main()
