"""The nightly install test's two decisions, against a stand-in gh (nothing reaches
GitHub): whether main has new commits since the last nightly run that passed, and
which tracking issue a failure opens, reopens or comments on."""
import contextlib
import io
import tempfile
import unittest
from pathlib import Path

import nightly
import release_draft as rd
import release_fixture as fx

HEAD = 'a' * 40
OLDER = 'b' * 40
RUN = 'https://github.com/example/actions/runs/7'


def run(sha, number, event='schedule', conclusion='success', branch='main',
        workflow=nightly.WORKFLOW):
    return {'workflow': workflow, 'headSha': sha, 'headBranch': branch, 'event': event,
            'status': 'completed', 'conclusion': conclusion, 'databaseId': number,
            'url': f'https://github.com/example/actions/runs/{number}'}


def issue(number, title=nightly.TITLE, state='OPEN'):
    return {'number': number, 'title': title, 'state': state, 'body': '', 'comments': []}


class Repo:
    def setUp(self):
        self.output = Path(tempfile.mkdtemp(prefix='nightly-out-')) / 'github_output'
        self.addCleanup(lambda: __import__('shutil').rmtree(self.output.parent))

    def repo(self, **kwargs):
        repo = fx.FakeRepo(**kwargs)
        self.addCleanup(repo.remove)
        return repo

    def main(self, repo, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = nightly.main([*args, '--gh', str(repo.gh), '--github-output',
                                 str(self.output)])
        return code, out.getvalue() + err.getvalue()


class NewCommits(Repo, unittest.TestCase):
    def changes(self, repo):
        return self.main(repo, 'changes', '--commit', HEAD)

    def test_the_first_nightly_runs_the_test(self):
        code, out = self.changes(self.repo())
        self.assertEqual(code, 0, out)
        self.assertEqual(self.output.read_text(), 'test=true\n')
        self.assertIn('no nightly run has passed yet', out)

    def test_main_unchanged_since_the_last_passed_nightly_skips_the_test(self):
        code, out = self.changes(self.repo(runs=[run(HEAD, 9)]))
        self.assertEqual(code, 0, out)
        self.assertEqual(self.output.read_text(), 'test=false\n')
        self.assertIn('https://github.com/example/actions/runs/9', out)

    def test_new_commits_on_main_run_the_test(self):
        code, out = self.changes(self.repo(runs=[run(OLDER, 9), run(HEAD, 8)]))
        self.assertEqual(self.output.read_text(), 'test=true\n')
        self.assertIn(OLDER, out)

    def test_a_failed_nightly_on_the_same_commit_does_not_count(self):
        """After a failure the test runs again the next night, with or without new
        commits, until it passes: a failure is never taken as tested."""
        repo = self.repo(runs=[run(HEAD, 10, conclusion='failure'), run(OLDER, 9)])
        self.changes(repo)
        self.assertEqual(self.output.read_text(), 'test=true\n')

    def test_only_scheduled_runs_on_main_count(self):
        repo = self.repo(runs=[run(HEAD, 12, event='workflow_dispatch'),
                               run(HEAD, 11, branch='other'),
                               run(HEAD, 10, workflow=rd.INSTALL_TEST_WORKFLOW),
                               run(OLDER, 9)])
        self.changes(repo)
        self.assertEqual(self.output.read_text(), 'test=true\n')
        self.assertIn(f'--workflow {nightly.WORKFLOW} --event schedule --branch main '
                      '--status success', repo.calls()[0])

    def test_a_gh_failure_fails_the_decision_rather_than_skip_the_test(self):
        repo = self.repo()
        (repo.state / 'settings.json').write_text('not json')
        code, out = self.changes(repo)
        self.assertEqual(code, 1, out)
        self.assertIn('listing the runs of nightly.yml failed', out)
        self.assertFalse(self.output.exists())

    def test_only_a_full_commit_is_taken(self):
        code, out = self.main(self.repo(), 'changes', '--commit', 'main')
        self.assertEqual(code, 2)
        self.assertFalse(self.output.exists())


class TrackingIssue(Repo, unittest.TestCase):
    def report(self, repo):
        return self.main(repo, 'report', '--commit', HEAD, '--run-url', RUN)

    def test_the_first_failure_opens_the_issue_with_the_run_and_commit(self):
        repo = self.repo()
        code, out = self.report(repo)
        self.assertEqual(code, 0, out)
        [opened] = repo.issues()
        self.assertEqual(opened['title'], nightly.TITLE)
        self.assertEqual(opened['state'], 'OPEN')
        self.assertIn(RUN, opened['body'])
        self.assertIn(HEAD, opened['body'])
        self.assertIn('Opened https://github.com/R/issues/1', out)

    def test_a_later_failure_comments_on_the_open_issue(self):
        repo = self.repo(issues=[issue(4)])
        code, out = self.report(repo)
        self.assertEqual(code, 0, out)
        [tracking] = repo.issues()
        self.assertEqual(len(tracking['comments']), 1)
        self.assertIn(RUN, tracking['comments'][0])
        self.assertIn(HEAD, tracking['comments'][0])
        self.assertFalse([c for c in repo.calls() if 'issue create' in c])

    def test_a_closed_issue_is_reopened_and_commented_on(self):
        repo = self.repo(issues=[issue(3, state='CLOSED'), issue(8, state='CLOSED')])
        code, out = self.report(repo)
        self.assertEqual(code, 0, out)
        newest = repo.issues()[1]
        self.assertEqual(newest['state'], 'OPEN')
        self.assertEqual(len(newest['comments']), 1)
        self.assertEqual(repo.issues()[0]['state'], 'CLOSED', 'only the newest is reopened')
        self.assertFalse([c for c in repo.calls() if 'issue create' in c])

    def test_an_open_issue_wins_over_a_closed_one(self):
        repo = self.repo(issues=[issue(3), issue(8, state='CLOSED')])
        self.report(repo)
        self.assertEqual(len(repo.issues()[0]['comments']), 1)
        self.assertEqual(repo.issues()[1]['state'], 'CLOSED')

    def test_issues_whose_title_only_shares_words_are_left_alone(self):
        similar = issue(2, title=f'{nightly.TITLE}: flaky download')
        repo = self.repo(issues=[similar])
        self.report(repo)
        issues = repo.issues()
        self.assertEqual(len(issues), 2, 'a tracking issue of its own was opened')
        self.assertEqual(issues[0]['comments'], [])

    def test_a_failure_to_reach_issues_fails_the_report(self):
        code, out = self.report(self.repo(fail_issues=True))
        self.assertEqual(code, 1)
        self.assertIn('HTTP 502', out)


if __name__ == '__main__':
    unittest.main()
