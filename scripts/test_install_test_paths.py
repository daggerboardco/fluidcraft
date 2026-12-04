"""Which changes run the start and install tests on a pull request or a push
(docs/adr/0020): against a real git history in a temporary repository."""
import contextlib
import io
from pathlib import Path
import subprocess
import tempfile
import unittest

import install_test_paths as paths


def git(repo, *args):
    return subprocess.run(['git', '-C', str(repo), *args], check=True, capture_output=True,
                          text=True).stdout.strip()


class Matching(unittest.TestCase):
    def test_packaging_install_and_solver_setup_files_run_the_tests(self):
        for name in ('.github/workflows/ci.yml', 'packaging/linux/build.sh',
                     'packaging/aur/fluidcraft-bin/PKGBUILD.in', 'Cargo.toml',
                     'data/update-key.pem', 'data/openfoam-org.asc',
                     'scripts/install_test.py', 'scripts/install_solve.py',
                     'scripts/aur_package.py', 'scripts/update_manifest.py',
                     'scripts/install_test_paths.py',
                     'tests/fixtures/install-pipe/example.json', 'src/solver_setup.rs',
                     'src/solver_setup_arch_tests.rs', 'src/bin/gui/solver_setup.rs',
                     'src/launch.rs'):
            self.assertTrue(paths.runs_tests([name]), name)

    def test_other_changes_do_not(self):
        for name in ('src/main.rs', 'README.md', 'Cargo.lock', 'docs/adr/0020-x.md',
                     'scripts/check_privacy.py', 'tests/fixtures/other/example.json',
                     'packagingx/file', 'src/launch.rs.orig', 'xCargo.toml'):
            self.assertFalse(paths.runs_tests([name]), name)

    def test_one_matching_file_among_others_is_enough(self):
        self.assertTrue(paths.runs_tests(['README.md', 'packaging/linux/install.sh']))
        self.assertFalse(paths.runs_tests([]))


class Changes(unittest.TestCase):
    def setUp(self):
        self.repo = Path(tempfile.mkdtemp(prefix='paths-'))
        self.addCleanup(subprocess.run, ['rm', '-rf', str(self.repo)])
        git(self.repo, 'init', '-q', '-b', 'main')
        git(self.repo, 'config', 'user.email', 'test@example.invalid')
        git(self.repo, 'config', 'user.name', 'Test')
        self.base = self.commit('README.md')

    def commit(self, *names):
        for name in names:
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(path.read_text() + 'x' if path.exists() else 'x')
        git(self.repo, 'add', '-A')
        git(self.repo, 'commit', '-q', '-m', 'change')
        return git(self.repo, 'rev-parse', 'HEAD')

    def decide(self, *args):
        out = Path(self.repo) / 'github-output'
        out.unlink(missing_ok=True)
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            code = paths.main(['--repo', str(self.repo), '--github-output', str(out), *args])
        self.assertEqual(code, 0, printed.getvalue())
        return out.read_text(), printed.getvalue()

    def test_a_change_to_packaging_since_the_base_runs_the_tests(self):
        head = self.commit('src/main.rs', 'packaging/linux/build.sh')
        output, printed = self.decide('--base', self.base, '--head', head)
        self.assertEqual(output, 'test=true\n')
        self.assertIn('packaging/linux/build.sh', printed)

    def test_an_unrelated_change_skips_them(self):
        head = self.commit('src/main.rs')
        output, printed = self.decide('--base', self.base, '--head', head)
        self.assertEqual(output, 'test=false\n')
        self.assertIn('skipped', printed)

    def test_every_commit_between_base_and_head_counts(self):
        self.commit('packaging/linux/build.sh')
        head = self.commit('src/main.rs')
        self.assertEqual(self.decide('--base', self.base, '--head', head)[0], 'test=true\n')

    def test_no_base_a_new_branch_or_an_unknown_base_runs_them(self):
        head = self.commit('src/main.rs')
        for base in ('', '0' * 40, 'f' * 40):
            output, printed = self.decide('--base', base, '--head', head)
            self.assertEqual(output, 'test=true\n', base)
            self.assertIn('every test runs', printed)

    def test_asked_for_explicitly_runs_them_whatever_changed(self):
        head = self.commit('src/main.rs')
        output, _ = self.decide('--base', self.base, '--head', head, '--always')
        self.assertEqual(output, 'test=true\n')


if __name__ == '__main__':
    unittest.main()
