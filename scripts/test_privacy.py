"""Synthetic sensitive fixtures are assembled at runtime, never published literally."""
import contextlib
import hashlib
import io
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import check_privacy as guard


def private_path():
    return '/'.join(['', 'home', 'synthetic-user', 'private-file'])


class Patterns(unittest.TestCase):
    def test_clean(self):
        for value in [b'src/main.rs', b'https://example.org/docs', b'<workspace>/case', b'1.2.3.4']:
            self.assertEqual(guard.findings(value), [])

    def test_sensitive(self):
        values = [private_path(), '/'.join(['', 'mnt', 'synthetic-disk', 'case']),
                  '\\'.join(['C:', 'Users', 'synthetic-user', 'case']),
                  '.'.join(['192', '168', '20', '30']),
                  'gh' + 'p_' + 'x' * 30,
                  'https://' + 'user:password' + '@example.org',
                  '-----BEGIN ' + 'PRIVATE KEY-----']
        for value in values:
            with self.subTest(kind=values.index(value)):
                self.assertTrue(guard.findings(value.encode()))


class ProductNames(unittest.TestCase):
    """The shipped set holds hashes only; a made-up name stands in for its words."""
    made_up = 'zz' + 'example' + 'product'

    def hashes(self):
        return guard.NAME_HASHES | {hashlib.sha256(self.made_up.encode()).hexdigest()}

    def test_shipped_set_is_hashes_only(self):
        self.assertEqual(len(guard.NAME_HASHES), 17)
        for value in guard.NAME_HASHES:
            self.assertRegex(value, '^[0-9a-f]{64}$')

    def test_tokens_are_lowercase_words_and_adjacent_joins(self):
        self.assertEqual(list(guard.tokens(b'Fluid-Craft v14')),
                         [b'fluid', b'craft', b'v14', b'fluidcraft', b'craftv14'])

    def test_matches_any_case_and_split(self):
        word = self.made_up
        for text in [word, word.upper(), f'(see {word}).', word[:6] + '-' + word[6:],
                     word[:6] + ' ' + word[6:], word[:6] + '_' + word[6:]]:
            with self.subTest(text=text):
                self.assertTrue(guard.names_hashed(text.encode(), self.hashes()))

    def test_no_match_inside_longer_words(self):
        for text in ['x' + self.made_up, self.made_up + 's', 'zz example', 'product']:
            with self.subTest(text=text):
                self.assertFalse(guard.names_hashed(text.encode(), self.hashes()))

    def test_reported_as_category(self):
        with patch.object(guard, 'NAME_HASHES', self.hashes()):
            self.assertEqual(guard.findings(self.made_up.encode()), ['proprietary-name'])
        self.assertEqual(guard.findings(b'OpenFOAM and Fluidcraft'), [])


class Repository(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.previous = Path.cwd()
        os.chdir(self.temp.name)
        self.git('init', '-q')
        self.git('config', 'user.name', 'Synthetic Reviewer')
        self.git('config', 'user.email', 'reviewer@example.org')
        Path('safe.txt').write_text('safe')
        self.git('add', '.')
        self.git('commit', '-qm', 'clean baseline')
        self.base = self.git('rev-parse', 'HEAD').strip()

    def tearDown(self):
        os.chdir(self.previous)
        self.temp.cleanup()

    def git(self, *args):
        return subprocess.check_output(['git', *args], stderr=subprocess.PIPE).decode()

    def test_clean_repository(self):
        self.assertEqual(guard.scan(self.base), [])

    def test_tracked_content_and_redaction(self):
        Path('safe.txt').write_bytes(b'\0' + private_path().encode())
        reports = '\n'.join(guard.scan(self.base))
        self.assertIn('private-path', reports)
        self.assertNotIn(private_path(), reports)
        self.assertNotIn('safe.txt', reports)

    def test_outgoing_message_and_range(self):
        self.git('commit', '--allow-empty', '-qm', private_path())
        self.assertTrue(guard.scan(self.base))
        self.assertTrue(guard.scan())
        self.assertEqual(guard.scan('HEAD'), [])

    def test_name_in_tracked_content_and_message(self):
        word = ProductNames.made_up
        with patch.object(guard, 'NAME_HASHES', ProductNames().hashes()):
            Path('safe.txt').write_text(word[:6] + '-' + word[6:])
            self.assertIn('proprietary-name', '\n'.join(guard.scan(self.base)))
            Path('safe.txt').write_text('safe')
            self.git('commit', '--allow-empty', '-qm', word)
            reports = guard.scan(self.base)
            self.assertEqual(reports, ['commit item 1: proprietary-name [redacted]'])

    def test_untracked_excluded(self):
        Path('untracked.txt').write_text(private_path())
        self.assertEqual(guard.scan(self.base), [])

    def test_symlink_not_followed(self):
        Path('link').symlink_to(private_path())
        self.git('add', 'link')
        self.assertTrue(guard.scan(self.base))

    def test_invalid_revision_redacted(self):
        output = io.StringIO()
        with patch('sys.argv', ['check_privacy.py', '--base', 'missing']), contextlib.redirect_stdout(output):
            self.assertEqual(guard.main(), 2)
        self.assertNotIn('missing', output.getvalue())

    def test_subdirectory_scans_root_and_nested_files(self):
        Path('nested').mkdir()
        Path('nested/child.txt').write_text('safe')
        self.git('add', 'nested/child.txt')
        Path('safe.txt').write_text(private_path())
        expected = guard.scan(self.base)
        self.assertTrue(expected)
        os.chdir('nested')
        self.assertEqual(guard.scan(self.base), expected)
        Path('child.txt').write_text(private_path())
        self.assertEqual(len(guard.scan(self.base)), 2)

    def test_parser_errors_redact_arguments_and_program(self):
        secret = private_path()
        for args in [[secret], ['--unexpected', secret], ['--base']]:
            stdout, stderr = io.StringIO(), io.StringIO()
            with patch('sys.argv', [secret] + args), contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                with self.assertRaises(SystemExit) as raised:
                    guard.main()
            self.assertEqual(raised.exception.code, 2)
            self.assertEqual(stdout.getvalue(), '')
            self.assertEqual(stderr.getvalue(), 'Privacy check incomplete: invalid arguments [redacted]\n')

    def test_help_redacts_program(self):
        stdout, stderr = io.StringIO(), io.StringIO()
        with patch('sys.argv', [private_path(), '--help']), contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            with self.assertRaises(SystemExit) as raised:
                guard.main()
        self.assertEqual(raised.exception.code, 0)
        self.assertNotIn(private_path(), stdout.getvalue() + stderr.getvalue())
        self.assertIn('check_privacy.py', stdout.getvalue())

    def test_exit_status(self):
        with patch('sys.argv', ['check_privacy.py']), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(guard.main(), 0)
            Path('safe.txt').write_text(private_path())
            self.assertEqual(guard.main(), 1)


if __name__ == '__main__':
    unittest.main()
