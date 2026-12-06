#!/usr/bin/env python3
"""Flag words the domain glossary (CONTEXT.md) lists under _Avoid_ in user-visible text.

What is checked:
  * string literals in the GUI's Rust source (src/bin/gui.rs and src/bin/gui/**/*.rs);
  * the prose of the changelog fragments (changes/*.md, not their README).

Rules, chosen to keep false positives low:
  * Each _Avoid_ line gives one entry's words, split at commas and semicolons. A word
    with a qualifier, such as "ribbon (for this row)" or "Settings (when meaning
    per-case setup)", is wrong only in the sense the qualifier names: it is left to the
    reviewer and never checked here. So is a few ordinary words (ORDINARY) that the
    glossary itself uses in other senses ("in case", "run", "Export video…", the solver
    "upgrade" of Set up solver).
  * A match is a whole word or phrase, in any case, optionally plural ("slices"); never
    part of a longer word ("subslice") or of a hyphenated name ("flow-box").
  * A glossary term that contains the word is fine: "View toolbar" is not "toolbar".
  * In Rust, only text a user can read counts: string literals, not identifiers, types
    (a `&[f32]` slice), comments or char literals. A literal without spaces is a key or
    an identifier ("slice-list", "slice_offset") unless it is one capitalised word
    ("Slice", a label). Literals inside assert!, panic!, expect(), log and print
    macros and attributes are developer messages and are skipped, as are test code:
    files named *_tests.rs or tests.rs, modules gui.rs includes only under cfg(test),
    and items after a #[cfg(test)] attribute.
  * In a changelog fragment, headings, code spans, fenced code and link targets are
    skipped.

Wording already on main when this check was added is listed in
scripts/glossary_allow.txt, one `path:text` per line: a finding is allowed when its line
in that file contains the text. Reword it and remove its line; never add a line for new
wording. `--write-allow` rewrites the list from the current findings (for a CONTEXT.md
change that adds a word main already uses; say so in the pull request).
`--base <commit>` reports only lines added since that commit, as check_privacy.py does.
"""
import argparse
from dataclasses import dataclass, field
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
ALLOW = Path('scripts') / 'glossary_allow.txt'

# Ordinary words the glossary itself uses in other senses: not checked alone.
ORDINARY = frozenset({'case', 'run', 'export', 'report', 'section', 'repair', 'dictionary',
                      'upgrade'})

# Calls and macros whose string arguments are developer messages, not UI text.
DEVELOPER_CALLS = frozenset({
    'assert', 'assert_eq', 'assert_ne', 'debug_assert', 'debug_assert_eq', 'debug_assert_ne',
    'assert_matches', 'panic', 'unreachable', 'todo', 'unimplemented', 'expect', 'expect_err',
    'warn', 'error', 'info', 'debug', 'trace', 'println', 'eprintln', 'print', 'eprint',
    'dbg', 'include_str', 'include_bytes', 'env', 'option_env', 'id_salt', 'push_id',
})


@dataclass
class Entry:
    term: str
    avoid: list = field(default_factory=list)


@dataclass
class Glossary:
    entries: list
    terms: list


@dataclass
class Finding:
    path: str
    line: int
    word: str
    use: str
    text: str


def split_top_level(text):
    """Split at commas and semicolons outside parentheses."""
    parts, depth, start = [], 0, 0
    for i, c in enumerate(text):
        if c == '(':
            depth += 1
        elif c == ')':
            depth -= 1
        elif c in ',;' and depth == 0:
            parts.append(text[start:i])
            start = i + 1
    parts.append(text[start:])
    return [p.strip() for p in parts if p.strip()]


def avoid_word(item):
    """The word an _Avoid_ item forbids everywhere, or None when it has a qualifier."""
    if '(' in item or '**' in item:
        return None
    quoted = re.fullmatch(r'"([^"]+)"', item)
    if '"' in item and not quoted:
        return None
    word = (quoted.group(1) if quoted else item).lower()
    return None if word in ORDINARY else word


def parse_context(text):
    entries, terms, current = [], [], None
    for line in text.splitlines():
        if line.startswith('**') and line.rstrip().endswith(':'):
            names = re.findall(r'\*\*(.+?)\*\*', line)
            terms.extend(names)
            current = Entry(' / '.join(names))
            entries.append(current)
        elif line.startswith('_Avoid_:') and current is not None:
            for item in split_top_level(line[len('_Avoid_:'):]):
                word = avoid_word(item)
                if word and word not in current.avoid:
                    current.avoid.append(word)
    return Glossary(entries, terms)


def phrase_pattern(phrase, plural=True):
    words = phrase.split()
    body = r'\s+'.join(re.escape(w) for w in words)
    return re.compile(r'(?<![\w-])' + body + (r'(?:e?s)?' if plural else '') + r'(?![\w-])',
                      re.IGNORECASE)


class Matcher:
    def __init__(self, glossary):
        uses = {}
        for entry in glossary.entries:
            for word in entry.avoid:
                uses.setdefault(word, []).append(entry.term)
        self.words = [(phrase_pattern(w), ' or '.join(f'"{t}"' for t in ts))
                      for w, ts in uses.items()]
        self.terms = [phrase_pattern(t) for t in sorted(glossary.terms, key=len, reverse=True)]

    def find(self, text):
        """(matched text, terms to use) for each avoided word in `text`; a match that lies
        inside a glossary term ("toolbar" in "View toolbar") is not one."""
        text = re.sub(r'\\[nrt0]', '  ', text).replace('\\"', ' "')
        terms = [m.span() for term in self.terms for m in term.finditer(text)]
        found = []
        for pattern, use in self.words:
            for m in pattern.finditer(text):
                if not any(a <= m.start() and m.end() <= b for a, b in terms):
                    found.append((m.start(), m.group(), use))
        return [(word, use) for _, word, use in sorted(found)]


# --- Rust string literals -------------------------------------------------------------

IDENT_BEFORE = re.compile(r'([A-Za-z_][A-Za-z0-9_]*)\s*!?\s*$')
CHAR_LITERAL = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^\\'\n])'")
TEST_ATTRIBUTE = re.compile(r'#!?\[\s*cfg\s*\((?!.*\bnot\s*\().*\btest\b')


def is_test_file(path):
    name = Path(path).name
    return name.endswith('_tests.rs') or name == 'tests.rs'


def user_visible(literal):
    text = re.sub(r'\\[nrt0]', ' ', literal)
    if re.search(r'\s', text):
        return True
    return bool(re.fullmatch(r'[A-Z][A-Za-z0-9…]*', text))


def rust_strings(source, path=''):
    """(line, text) of each user-visible string literal, one per source line it spans."""
    if is_test_file(path):
        return []
    out = []
    stack = []  # (closing bracket, callee or marker)
    test_depth = None  # stack depth of the item after a #[cfg(test)] attribute
    attribute_start = []
    i, line, n = 0, 1, len(source)

    def skipped():
        if test_depth is not None and len(stack) >= test_depth:
            return True
        return any(name in DEVELOPER_CALLS or name in ('#attr', '#test') for _, name in stack)

    def string_at(start, end_quote_len, raw):
        """Read a literal whose text starts at `start`; return (end index, pieces)."""
        nonlocal line
        j, pieces, piece, piece_line = start, [], [], line
        while j < n:
            c = source[j]
            if not raw and c == '\\' and j + 1 < n:
                if source[j + 1] == '\n':
                    pieces.append((piece_line, ''.join(piece)))
                    piece, line = [], line + 1
                    j += 2
                    while j < n and source[j] in ' \t':
                        j += 1
                    piece_line = line
                    continue
                piece.append(source[j:j + 2])
                j += 2
                continue
            if c == '"' and source[j + 1:j + end_quote_len] == '#' * (end_quote_len - 1):
                pieces.append((piece_line, ''.join(piece)))
                return j + end_quote_len, pieces
            if c == '\n':
                pieces.append((piece_line, ''.join(piece)))
                piece, line = [], line + 1
                piece_line = line
            else:
                piece.append(c)
            j += 1
        raise ValueError(f'{path}: unterminated string literal')

    while i < n:
        c = source[i]
        if c == '\n':
            line += 1
            i += 1
        elif source.startswith('//', i):
            i = source.find('\n', i)
            i = n if i < 0 else i
        elif source.startswith('/*', i):
            depth, i = 1, i + 2
            while i < n and depth:
                if source.startswith('/*', i):
                    depth, i = depth + 1, i + 2
                elif source.startswith('*/', i):
                    depth, i = depth - 1, i + 2
                else:
                    line += source[i] == '\n'
                    i += 1
        elif c in 'rb' and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] == '_')) \
                and re.match(r'(?:br|rb?|b)(#*)"', source[i:i + 260]):
            m = re.match(r'(?:br|rb?|b)(#*)"', source[i:])
            raw = 'r' in m.group(0)
            end, pieces = string_at(i + m.end(), len(m.group(1)) + 1, raw)
            whole = ''.join(p for _, p in pieces)
            if not m.group(0).startswith('b') and not skipped() and user_visible(whole):
                out.extend(p for p in pieces if p[1].strip())
            i = end
        elif c == '"':
            end, pieces = string_at(i + 1, 1, False)
            whole = ''.join(p for _, p in pieces)
            if not skipped() and user_visible(whole):
                out.extend(p for p in pieces if p[1].strip())
            i = end
        elif c == "'":
            m = CHAR_LITERAL.match(source, i)
            i = m.end() if m else i + 1  # otherwise a lifetime
        elif c == '#' and re.match(r'#!?\[', source[i:i + 3]):
            attribute_start.append(i)
            stack.append((']', '#attr'))
            i = source.index('[', i) + 1
        elif c in '([{':
            m = IDENT_BEFORE.search(source, max(0, i - 80), i)
            name = m.group(1) if m else None
            if c == '{' and test_depth is not None and len(stack) == test_depth:
                name = '#test'
                test_depth = None
            stack.append((')]}'['([{'.index(c)], name))
            i += 1
        elif c in ')]}':
            closing, name = stack.pop() if stack else (c, None)
            if name == '#attr':
                start = attribute_start.pop()
                if TEST_ATTRIBUTE.match(source[start:i + 1]):
                    test_depth = len(stack)
            if test_depth is not None and len(stack) < test_depth:
                test_depth = None
            i += 1
        elif c in ';,' and test_depth is not None and len(stack) == test_depth:
            test_depth = None
            i += 1
        else:
            i += 1
    return out


def test_only_paths(root):
    """GUI files that src/bin/gui.rs includes only under cfg(test)."""
    gui = root / 'src' / 'bin' / 'gui.rs'
    if not gui.is_file():
        return set()
    found = set()
    # Line by line: the attributes stacked above one `mod`. A #[cfg(...)] naming
    # test (and not not(...)) marks the next #[path = "..."] as test-only; any
    # other line that is not an attribute ends the stack. No regular expression
    # here spans lines, so none can backtrack across many attributes.
    test_only = False
    for line in gui.read_text().splitlines():
        line = line.strip()
        if not line.startswith('#['):
            test_only = False
            continue
        if line.startswith('#[cfg(') and line.endswith(')]'):
            condition = line[len('#[cfg('):-2]
            if re.search(r'\btest\b', condition) and 'not(' not in condition:
                test_only = True
            continue
        path = re.fullmatch(r'#\[path = "([^"]+)"\]', line)
        if path and test_only:
            found.add((gui.parent / path.group(1)).resolve())
    return found


# --- Changelog prose ------------------------------------------------------------------

def markdown_lines(text):
    fenced = False
    for number, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith(('```', '~~~')):
            fenced = not fenced
            continue
        if fenced or line.lstrip().startswith('#'):
            continue
        line = re.sub(r'(`+).*?\1', ' ', line)
        line = re.sub(r'\]\([^)]*\)', ']', line)
        line = re.sub(r'https?://\S+', ' ', line)
        yield number, line


def check_text(text, glossary, path):
    matcher = glossary if isinstance(glossary, Matcher) else Matcher(glossary)
    pieces = markdown_lines(text) if path.endswith('.md') else rust_strings(text, path)
    found = []
    for number, piece in pieces:
        for word, use in matcher.find(piece):
            source_line = text.splitlines()[number - 1] if path.endswith('.rs') else None
            found.append(Finding(path, number, word, use,
                                 (source_line or text.splitlines()[number - 1]).strip()))
    return found


def report(finding):
    return (f'{finding.path}:{finding.line}: "{finding.word}" is listed under _Avoid_ in '
            f'CONTEXT.md: use {finding.use}')


# --- Allow-list -----------------------------------------------------------------------

def parse_allow(text):
    entries = set()
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.startswith('#'):
            continue
        path, sep, needle = line.partition(':')
        if not sep or not needle.strip() or ' ' in path:
            raise ValueError(f'{ALLOW}:{number}: expected path:text')
        entries.add((path, needle.strip()))
    return entries


def apply_allow(found, allow):
    kept, used = [], set()
    for finding in found:
        hits = {(p, t) for p, t in allow if p == finding.path and t in finding.text}
        if hits:
            used |= hits
        else:
            kept.append(finding)
    return kept, used


def allow_text(found):
    header = (
        '# Wording on main when scripts/check_glossary.py was added (main at ada6b56),\n'
        '# grandfathered so main passes: each line is `path:text`, and a finding is allowed\n'
        '# when its line in that file contains the text. Reword it to the glossary term and\n'
        '# remove its line; never add a line for new wording.\n'
    )
    lines = sorted({f'{f.path}:{f.text}' for f in found})
    return header + ''.join(line + '\n' for line in lines)


# --- Running --------------------------------------------------------------------------

def git(root, *args):
    return subprocess.run(['git', '-C', str(root), *args], check=True,
                          capture_output=True, text=True).stdout


def checked_files(root):
    excluded = test_only_paths(root)
    files = [root / 'src' / 'bin' / 'gui.rs'] + sorted((root / 'src' / 'bin' / 'gui').rglob('*.rs'))
    files = [f for f in files if f.is_file() and f.resolve() not in excluded]
    files += sorted(f for f in (root / 'changes').glob('*.md') if f.name != 'README.md')
    return files


def added_lines(root, base):
    """{path: set of line numbers} added since `base` in the working tree."""
    commit = git(root, 'rev-parse', '--verify', '--end-of-options', base + '^{commit}').strip()
    diff = git(root, 'diff', '--unified=0', '--no-color', '--no-ext-diff', commit, '--')
    added, path = {}, None
    for line in diff.splitlines():
        if line.startswith('+++ '):
            path = line[6:] if line.startswith('+++ b/') else None
        elif line.startswith('@@') and path:
            m = re.search(r'\+(\d+)(?:,(\d+))?', line)
            start, count = int(m.group(1)), int(m.group(2) or 1)
            added.setdefault(path, set()).update(range(start, start + count))
    return added


def scan(root):
    matcher = Matcher(parse_context((root / 'CONTEXT.md').read_text()))
    found = []
    for path in checked_files(root):
        found += check_text(path.read_text(), matcher, path.relative_to(root).as_posix())
    return found


def main(argv=None):
    parser = argparse.ArgumentParser(prog='check_glossary.py', description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--base', help='report only lines added since this commit')
    parser.add_argument('--write-allow', action='store_true',
                        help=f'rewrite {ALLOW} from the current findings')
    parser.add_argument('--root', type=Path, default=ROOT, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    root = args.root
    try:
        found = scan(root)
        if args.write_allow:
            (root / ALLOW).write_text(allow_text(found))
            print(f'Glossary check: wrote {len(found)} finding(s) to {ALLOW}.')
            return 0
        allow_file = root / ALLOW
        allow = parse_allow(allow_file.read_text()) if allow_file.is_file() else set()
        found, used = apply_allow(found, allow)
        unused = sorted(allow - used)
        if args.base:
            added = added_lines(root, args.base)
            found = [f for f in found if f.line in added.get(f.path, ())]
    except (OSError, ValueError, subprocess.CalledProcessError) as e:
        print(f'Glossary check incomplete: {getattr(e, "stderr", None) or e}'.rstrip())
        return 2
    for finding in found:
        print(report(finding))
    for path, text in unused:
        print(f'note: {ALLOW} no longer matches anything: {path}:{text[:60]} (remove the line)')
    print(f'Glossary check: {len(found)} finding(s).')
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
