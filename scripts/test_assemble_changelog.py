"""Changelog fragments (changes/) and their assembly into CHANGELOG.md."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest

import assemble_changelog as cl

CHANGELOG = """# Changelog

Intro.

## [Unreleased]

### Added

- Older entry.

## [0.1.0] - 2026-01-01

### Added

- First release.
"""


class Folder:
    def __init__(self, case, fragments, changelog=CHANGELOG):
        self.tmp = tempfile.TemporaryDirectory()
        case.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.changes = self.root / 'changes'
        self.changes.mkdir()
        (self.changes / 'README.md').write_text('# How to add a fragment\n\nProse.\n')
        for name, text in fragments.items():
            (self.changes / name).write_text(text)
        self.changelog = self.root / 'CHANGELOG.md'
        self.changelog.write_text(changelog)

    def run(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cl.main(['--changes', str(self.changes), '--changelog', str(self.changelog),
                            *args])
        return code, out.getvalue(), err.getvalue()


class Parse(unittest.TestCase):
    def test_sections_and_multi_line_items(self):
        text = '### Fixed\n\n- One\n  continued.\n- Two.\n\n### Added\n\n- Three.\n'
        self.assertEqual(cl.parse('12-a-b.md', text),
                         {'Fixed': ['- One\n  continued.', '- Two.'], 'Added': ['- Three.']})

    def test_refusals_say_what_to_do(self):
        cases = {
            ('Fix.md', '### Fixed\n\n- x\n'): 'name it',
            ('12-Fix.md', '### Fixed\n\n- x\n'): 'name it',
            ('fix-12.md', '### Fixed\n\n- x\n'): 'name it',
            ('12-fix.md', '## Fixed\n\n- x\n'): 'only "### <section>"',
            ('12-fix.md', '### Bugs\n\n- x\n'): 'only "### <section>"',
            ('12-fix.md', '- x\n'): 'before any',
            ('12-fix.md', '### Fixed\n\nProse.\n'): 'list item',
            ('12-fix.md', '### Fixed\n\n  indented\n'): 'outside a list item',
            ('12-fix.md', '### Fixed\n\n- x\n### Fixed\n\n- y\n'): 'given twice',
            ('12-fix.md', '### Fixed\n\n### Added\n\n- y\n'): 'Fixed has no entries',
            ('12-fix.md', '\n'): 'no entries',
        }
        for (name, text), message in cases.items():
            with self.subTest(name=name, text=text):
                with self.assertRaises(cl.FragmentError) as e:
                    cl.parse(name, text)
                self.assertIn(message, str(e.exception))


class Assemble(unittest.TestCase):
    def test_fragments_go_on_top_of_unreleased_newest_first_by_section(self):
        f = Folder(self, {
            '7-older.md': '### Fixed\n\n- Seven fixed.\n\n### Added\n\n- Seven added.\n',
            '12-newer.md': '### Added\n\n- Twelve added.\n',
        })
        code, out, _ = f.run()
        self.assertEqual(code, 0)
        self.assertEqual(out, CHANGELOG.replace(
            '## [Unreleased]\n\n',
            '## [Unreleased]\n\n### Added\n\n- Twelve added.\n- Seven added.\n\n'
            '### Fixed\n\n- Seven fixed.\n\n'))
        # A dry run changes nothing.
        self.assertEqual(f.changelog.read_text(), CHANGELOG)
        self.assertTrue((f.changes / '7-older.md').exists())

    def test_write_keeps_everything_else_and_removes_only_fragments(self):
        f = Folder(self, {'7-older.md': '### Fixed\n\n- Seven fixed.\n'})
        code, _, _ = f.run('--write')
        self.assertEqual(code, 0)
        text = f.changelog.read_text()
        self.assertIn('- Older entry.', text)
        self.assertIn('## [0.1.0] - 2026-01-01', text)
        self.assertIn('- First release.', text)
        self.assertLess(text.index('- Seven fixed.'), text.index('- Older entry.'))
        self.assertEqual(sorted(p.name for p in f.changes.iterdir()), ['README.md'])

    def test_a_release_moves_unreleased_and_fragments_into_the_version(self):
        f = Folder(self, {'7-older.md': '### Fixed\n\n- Seven fixed.\n'})
        code, _, _ = f.run('--version', '0.2.0', '--date', '2027-01-15', '--write')
        self.assertEqual(code, 0)
        self.assertEqual(f.changelog.read_text(), """# Changelog

Intro.

## [Unreleased]

## [0.2.0] - 2027-01-15

### Fixed

- Seven fixed.

### Added

- Older entry.

## [0.1.0] - 2026-01-01

### Added

- First release.
""")

    def test_a_bad_fragment_stops_everything(self):
        f = Folder(self, {'7-ok.md': '### Fixed\n\n- ok\n', 'oops.md': '- no section\n'})
        code, out, err = f.run('--write')
        self.assertEqual(code, 1)
        self.assertIn('oops.md', err)
        self.assertEqual(out, '')
        self.assertEqual(f.changelog.read_text(), CHANGELOG)
        self.assertTrue((f.changes / '7-ok.md').exists())
        self.assertEqual(f.run('--check')[0], 1)

    def test_check_passes_good_fragments_and_no_fragments(self):
        self.assertEqual(Folder(self, {'7-ok.md': '### Fixed\n\n- ok\n'}).run('--check')[0], 0)
        self.assertEqual(Folder(self, {}).run('--check')[0], 0)
        f = Folder(self, {})
        self.assertEqual(f.run('--write')[0], 0)
        self.assertEqual(f.changelog.read_text(), CHANGELOG)

    def test_a_changelog_without_unreleased_is_refused(self):
        f = Folder(self, {'7-ok.md': '### Fixed\n\n- ok\n'}, changelog='# Changelog\n')
        code, _, err = f.run()
        self.assertEqual(code, 1)
        self.assertIn('Unreleased', err)

    def test_version_needs_a_date_and_both_their_shapes(self):
        f = Folder(self, {})
        for args in (['--version', '0.2.0'], ['--version', 'next', '--date', '2027-01-15'],
                     ['--version', '0.2.0', '--date', 'soon']):
            with self.subTest(args=args), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit):
                    f.run(*args)


class Repository(unittest.TestCase):
    def test_the_repository_fragments_are_valid(self):
        root = Path(__file__).resolve().parent.parent
        cl.fragments(root / 'changes')
        self.assertIn(cl.UNRELEASED, (root / 'CHANGELOG.md').read_text().splitlines())


if __name__ == '__main__':
    unittest.main()
