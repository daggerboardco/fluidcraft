"""The glossary check flags words CONTEXT.md lists under _Avoid_ in user-visible text only."""
import contextlib
import io
from pathlib import Path
import subprocess
import tempfile
import unittest

import check_glossary as glossary


CONTEXT = '''# Fluidcraft

## Language

**Plane**:
A named plane through the saved results.
_Avoid_: Slice, section, cut plane

**View toolbar**:
The row of tools directly above the 3D view.
_Avoid_: ribbon (for this row)

**Ribbon**:
The tool strip under the Menu bar.
_Avoid_: Stage tabs (navigation), toolbar

**Scenario**:
One complete setup of a Design.
_Avoid_: variant, case, run

**New case**:
A new Design study.
_Avoid_: STEP start (as a separate kind of start)

**Steady state** / **Transient**:
The two solution modes.
_Avoid_: "transient that stops when settled" (as a way to get a steady answer)

**Body material**:
Every imported body gets a material.
_Avoid_: Fluid region as the only body; importing only the fluid
'''


def entries():
    return glossary.parse_context(CONTEXT)


def avoided(text, path='src/bin/gui/x.rs'):
    return [(f.word, f.use.strip('"')) for f in glossary.check_text(text, entries(), path)]


class ParseContext(unittest.TestCase):
    def test_avoid_words_belong_to_their_entry(self):
        words = {e.term: e.avoid for e in entries().entries}
        self.assertEqual(words['Plane'], ['slice', 'cut plane'])
        self.assertEqual(words['Ribbon'], ['toolbar'])
        self.assertEqual(words['Steady state / Transient'], [])

    def test_qualified_words_are_left_to_the_reviewer(self):
        # "(for this row)", "(navigation)": the word is fine in other senses.
        words = [w for e in entries().entries for w in e.avoid]
        for word in ['ribbon', 'stage tabs', 'step start', 'transient that stops when settled']:
            with self.subTest(word=word):
                self.assertNotIn(word, words)

    def test_semicolons_split_like_commas(self):
        words = {e.term: e.avoid for e in entries().entries}
        self.assertEqual(words['Body material'],
                         ['fluid region as the only body', 'importing only the fluid'])

    def test_ordinary_words_are_not_checked_alone(self):
        words = {e.term: e.avoid for e in entries().entries}
        self.assertEqual(words['Scenario'], ['variant'])

    def test_terms_are_the_bold_headings(self):
        self.assertIn('View toolbar', entries().terms)
        self.assertIn('Steady state', entries().terms)
        self.assertIn('Transient', entries().terms)

    def test_the_repository_glossary_parses(self):
        parsed = glossary.parse_context(glossary.ROOT.joinpath('CONTEXT.md').read_text())
        self.assertGreater(len(parsed.entries), 40)
        self.assertTrue(any('slice' in e.avoid for e in parsed.entries))


class Matching(unittest.TestCase):
    def test_whole_word_any_case(self):
        self.assertEqual(avoided('"Slice 1 at the outlet"'), [('Slice', 'Plane')])
        self.assertEqual(avoided('"Add a SLICE"'), [('SLICE', 'Plane')])

    def test_plural_too(self):
        self.assertEqual(avoided('"Hide all slices"'), [('slices', 'Plane')])

    def test_not_inside_longer_words(self):
        self.assertEqual(avoided('"Sliced bread; subslice; invariant"'), [])

    def test_phrases_across_spaces(self):
        self.assertEqual(avoided('"Move the cut  plane"'), [('cut  plane', 'Plane')])

    def test_a_glossary_term_containing_the_word_is_fine(self):
        self.assertEqual(avoided('"Solve is on the View toolbar"'), [])
        self.assertEqual(avoided('"Solve is on the toolbar"'), [('toolbar', 'Ribbon')])

    def test_ordinary_words_pass(self):
        self.assertEqual(avoided('"In case the run fails, read the section"'), [])
        self.assertIn('case', glossary.ORDINARY)


class RustLiterals(unittest.TestCase):
    def literals(self, source, path='src/bin/gui/x.rs'):
        return [(line, text) for line, text in glossary.rust_strings(source, path)]

    def test_plain_and_escaped_strings(self):
        source = 'let a = "Add a slice";\nlet b = "say \\"slice\\" here";\n'
        self.assertEqual([t for _, t in self.literals(source)],
                         ['Add a slice', 'say \\"slice\\" here'])

    def test_line_numbers_are_where_the_text_is(self):
        source = 'fn f() {\n    label(\n        "first line \\\n         Slice here",\n    );\n}\n'
        found = glossary.check_text(source, entries(), 'src/bin/gui/x.rs')
        self.assertEqual([(f.line, f.word) for f in found], [(4, 'Slice')])

    def test_raw_strings(self):
        source = 'let a = r#"A "slice" view"#; let b = r"Raw slice";'
        self.assertEqual([t for _, t in self.literals(source)], ['A "slice" view', 'Raw slice'])

    def test_comments_chars_and_lifetimes_are_not_strings(self):
        source = ('// "a slice in a comment"\n/* "slice" /* nested */ "x" */\n'
                  "fn f<'a>(s: &'a [u8]) -> char { let q = '\"'; 'x' }\n"
                  'let s: &[f32] = &v[..]; // slice\n')
        self.assertEqual(self.literals(source), [])

    def test_identifier_like_strings_are_skipped(self):
        source = ('ui.push_id("slice-list", |ui| {});\n'
                  'let key = "slice_offset";\nlet f = "case/slice.json";\n'
                  'let label = "Slice";\nlet word = "slice";\n')
        self.assertEqual([t for _, t in self.literals(source)], ['Slice'])

    def test_developer_messages_are_skipped(self):
        source = ('assert!(ok, "the slice was not cut");\n'
                  'let v = x.expect("a slice");\n'
                  'panic!("slice {n}");\nlog::warn!("slice {e}");\n'
                  'debug_assert_eq!(a, b, "slice");\n#[ignore = "needs a slice"]\n'
                  'ui.label(format!("Slice {n}: {}", name));\n')
        self.assertEqual([t for _, t in self.literals(source)], ['Slice {n}: {}'])

    def test_test_modules_are_skipped(self):
        source = ('fn shown() -> &str { "Add slice" }\n'
                  '#[cfg(test)]\nmod tests {\n    fn t() { let s = "the slice { here"; }\n}\n'
                  '#[cfg(all(test, feature = "gui-tests"))]\nmod more { const A: &str = "Slice"; }\n'
                  'fn after() -> &str { "Slice after" }\n')
        self.assertEqual([t for _, t in self.literals(source)], ['Add slice', 'Slice after'])

    def test_test_files_are_skipped(self):
        self.assertEqual(self.literals('let a = "Add a slice";', 'src/bin/gui/fields_tests.rs'), [])


class Changelog(unittest.TestCase):
    def test_prose_is_checked_but_code_is_not(self):
        text = '### Added\n\n- Slices can be hidden; see `slice_offset` and ``a slice``.\n'
        found = glossary.check_text(text, entries(), 'changes/1-x.md')
        self.assertEqual([(f.line, f.word) for f in found], [(3, 'Slices')])

    def test_headings_and_links_targets_are_not_prose(self):
        text = '### Section\n\n- See [the plane](docs/slice.md) (#12).\n'
        self.assertEqual(glossary.check_text(text, entries(), 'changes/1-x.md'), [])


class AllowList(unittest.TestCase):
    def setUp(self):
        self.found = glossary.check_text('let a = "Add a slice";\nlet b = "Hide the slice";\n',
                                          entries(), 'src/bin/gui/x.rs')

    def test_an_entry_allows_its_line_in_its_file_only(self):
        allow = glossary.parse_allow('# reason\nsrc/bin/gui/x.rs:"Add a slice"\n'
                                     'src/bin/gui/y.rs:"Hide the slice"\n')
        kept, used = glossary.apply_allow(self.found, allow)
        self.assertEqual([f.line for f in kept], [2])
        self.assertEqual(used, {('src/bin/gui/x.rs', '"Add a slice"')})

    def test_written_entries_allow_everything_found(self):
        allow = glossary.parse_allow(glossary.allow_text(self.found))
        self.assertEqual(glossary.apply_allow(self.found, allow)[0], [])

    def test_malformed_lines_are_refused(self):
        with self.assertRaises(ValueError):
            glossary.parse_allow('no separator here\n')


class TestOnlyPaths(unittest.TestCase):
    def paths(self, gui_rs):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'src' / 'bin').mkdir(parents=True)
            (root / 'src' / 'bin' / 'gui.rs').write_text(gui_rs)
            base = (root / 'src' / 'bin').resolve()
            return {str(p.relative_to(base)) for p in glossary.test_only_paths(root)}

    def test_modules_under_cfg_test_only(self):
        gui = ('#[path = "gui/a.rs"]\nmod a;\n'
               '#[cfg(test)]\n#[path = "gui/b_tests.rs"]\nmod b_tests;\n'
               '#[cfg(all(test, feature = "gui-tests"))]\n#[allow(dead_code)]\n'
               '#[path = "gui/c.rs"]\nmod c;\n'
               '#[cfg(not(test))]\n#[path = "gui/d.rs"]\nmod d;\n'
               '#[cfg(test)]\nmod inline {}\n#[path = "gui/e.rs"]\nmod e;\n')
        self.assertEqual(self.paths(gui), {'gui/b_tests.rs', 'gui/c.rs'})

    def test_many_attributes_stay_fast(self):
        # CodeQL flagged the old single regular expression: exponential
        # backtracking on '#[cfg()]#[' followed by many ']#['.
        import time
        gui = '#[cfg()]#[' + ']#[' * 5000 + '\n'
        start = time.monotonic()
        self.assertEqual(self.paths(gui), set())
        self.assertLess(time.monotonic() - start, 1.0)


class Report(unittest.TestCase):
    def test_names_the_place_the_word_and_the_term(self):
        found = glossary.check_text('let a = "Add a slice";', entries(), 'src/bin/gui/x.rs')
        self.assertEqual(glossary.report(found[0]),
                         'src/bin/gui/x.rs:1: "slice" is listed under _Avoid_ in CONTEXT.md: '
                         'use "Plane"')


def git(root, *args):
    subprocess.run(['git', '-C', str(root), *args], check=True, capture_output=True)


class Repository(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        git(self.root, 'init', '-q')
        git(self.root, 'config', 'user.email', 'test@example.org')
        git(self.root, 'config', 'user.name', 'Test')
        (self.root / 'CONTEXT.md').write_text(CONTEXT)
        (self.root / 'scripts').mkdir()
        (self.root / 'scripts' / 'glossary_allow.txt').write_text('# none\n')
        (self.root / 'changes').mkdir()
        gui = self.root / 'src' / 'bin' / 'gui'
        gui.mkdir(parents=True)
        self.view = gui / 'view.rs'
        self.view.write_text('fn a() -> &str { "Add a slice" }\n')
        git(self.root, 'add', '.')
        git(self.root, 'commit', '-qm', 'base')

    def run_check(self, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = glossary.main(['--root', str(self.root), *args])
        return code, out.getvalue()

    def test_fails_naming_the_line(self):
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn('src/bin/gui/view.rs:1: "slice"', out)

    def test_write_allow_then_passes(self):
        self.assertEqual(self.run_check('--write-allow')[0], 0)
        self.assertEqual(self.run_check()[0], 0)
        self.view.write_text(self.view.read_text() + 'fn b() -> &str { "Move the slice" }\n')
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn('view.rs:2:', out)
        self.assertNotIn('view.rs:1:', out)

    def test_a_line_that_no_longer_matches_is_noted_not_failed(self):
        self.run_check('--write-allow')
        self.view.write_text('fn a() -> &str { "Add a plane" }\n')
        code, out = self.run_check()
        self.assertEqual(code, 0)
        self.assertIn('no longer matches anything: src/bin/gui/view.rs:', out)

    def test_base_reports_only_added_lines(self):
        self.view.write_text(self.view.read_text() + 'fn b() -> &str { "Move the slice" }\n')
        (self.root / 'changes' / '9-x.md').write_text('### Added\n\n- A cut plane.\n')
        git(self.root, 'add', '.')
        git(self.root, 'commit', '-qm', 'more')
        code, out = self.run_check('--base', 'HEAD~1')
        self.assertEqual(code, 1)
        self.assertIn('view.rs:2:', out)
        self.assertIn('changes/9-x.md:3: "cut plane"', out)
        self.assertNotIn('view.rs:1:', out)
        self.assertEqual(self.run_check('--base', 'HEAD')[0], 0)

    def test_a_bad_base_is_an_error_not_a_pass(self):
        code, _ = self.run_check('--base', 'no-such-ref')
        self.assertEqual(code, 2)


class ThisRepository(unittest.TestCase):
    def test_main_passes_with_its_allow_list(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = glossary.main([])
        self.assertEqual(code, 0, out.getvalue())


if __name__ == '__main__':
    unittest.main()
