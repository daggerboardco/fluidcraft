#!/usr/bin/env python3
"""Assemble the changelog fragments in changes/ into CHANGELOG.md.

Each pull request adds one fragment, changes/<PR-or-issue>-<slug>.md, instead
of editing CHANGELOG.md, so parallel pull requests never conflict there. A
fragment holds Keep a Changelog sections and their list items only:

    ### Added

    - What a user can now do (#123).

    ### Fixed

    - What no longer goes wrong.

Usage:
    assemble_changelog.py --check            check every fragment; exit 1 on a problem
    assemble_changelog.py                    print the assembled CHANGELOG.md
    assemble_changelog.py --write            write it and remove the fragments
    assemble_changelog.py --version 0.2.0 --date 2027-01-15 --write
                                             release: the Unreleased entries and the
                                             fragments become that version's section

Without --version the fragments are added at the top of [Unreleased], newest
(highest number) first within each section.
"""
import argparse
import re
import sys
from pathlib import Path

SECTIONS = ['Added', 'Changed', 'Deprecated', 'Removed', 'Fixed', 'Security']
NAME = re.compile(r'^(\d+)-[a-z0-9]+(?:-[a-z0-9]+)*\.md$')
UNRELEASED = '## [Unreleased]'
VERSION = re.compile(r'^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$')
DATE = re.compile(r'^\d{4}-\d{2}-\d{2}$')


class FragmentError(ValueError):
    pass


def parse(name, text):
    """The (section, items) of one fragment, in its order; each item is its
    lines joined with newlines. Raises FragmentError naming the problem."""
    if not NAME.match(name):
        raise FragmentError(f'{name}: name it <PR-or-issue number>-<slug>.md, '
                            'lower case, e.g. 123-outlet-pressure.md')
    sections = {}
    current = None
    item = None
    for number, line in enumerate(text.splitlines(), 1):
        where = f'{name}:{number}'
        if line.startswith('#'):
            heading = line[4:].strip() if line.startswith('### ') else None
            if heading not in SECTIONS:
                raise FragmentError(f'{where}: only "### <section>" headings, one of '
                                    f'{", ".join(SECTIONS)}')
            if heading in sections:
                raise FragmentError(f'{where}: section {heading} given twice')
            current = sections[heading] = []
            item = None
        elif line.startswith('- '):
            if current is None:
                raise FragmentError(f'{where}: a list item before any "### <section>"')
            item = [line]
            current.append(item)
        elif line.startswith('  ') and line.strip():
            if item is None:
                raise FragmentError(f'{where}: an indented line outside a list item')
            item.append(line)
        elif line.strip():
            raise FragmentError(f'{where}: write each entry as a list item ("- …")')
        else:
            item = None
    if not any(sections.values()):
        raise FragmentError(f'{name}: no entries')
    empty = [s for s, items in sections.items() if not items]
    if empty:
        raise FragmentError(f'{name}: section {empty[0]} has no entries')
    return {s: ['\n'.join(i) for i in items] for s, items in sections.items()}


def fragments(changes):
    """[(number, name, sections)] for every fragment in `changes`, newest
    first; README.md is the folder's own explanation."""
    found = []
    problems = []
    for path in sorted(changes.glob('*')) if changes.is_dir() else []:
        if path.name == 'README.md' or path.is_dir():
            continue
        try:
            sections = parse(path.name, path.read_text(encoding='utf-8'))
            found.append((int(NAME.match(path.name).group(1)), path.name, sections))
        except (FragmentError, UnicodeDecodeError) as e:
            problems.append(str(e))
    if problems:
        raise FragmentError('\n'.join(problems))
    return sorted(found, key=lambda f: (-f[0], f[1]))


def block(found):
    """The assembled sections, in Keep a Changelog order."""
    out = []
    for section in SECTIONS:
        items = [i for _, _, sections in found for i in sections.get(section, [])]
        if items:
            out.append(f'### {section}\n\n' + '\n'.join(items) + '\n')
    return '\n'.join(out)


def assemble(changelog, found, version=None, date=None):
    """`changelog` with the fragments' entries added."""
    if UNRELEASED not in changelog.splitlines():
        raise FragmentError(f'CHANGELOG.md has no "{UNRELEASED}" heading')
    if not found:
        return changelog
    head, rest = changelog.split(UNRELEASED + '\n', 1)
    new = block(found)
    if version is None:
        return f'{head}{UNRELEASED}\n\n{new}\n{rest.lstrip(chr(10))}'
    # A release: what was under Unreleased joins the fragments in the new
    # version's section; Unreleased is left empty.
    match = re.search(r'^## \[', rest, re.M)
    unreleased, older = (rest[:match.start()], rest[match.start():]) if match else (rest, '')
    body = new + ('\n' + unreleased.strip('\n') + '\n' if unreleased.strip() else '')
    tail = '\n' + older if older else ''
    return f'{head}{UNRELEASED}\n\n## [{version}] - {date}\n\n{body}{tail}'


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--changes', type=Path, default=Path('changes'))
    parser.add_argument('--changelog', type=Path, default=Path('CHANGELOG.md'))
    parser.add_argument('--check', action='store_true')
    parser.add_argument('--write', action='store_true')
    parser.add_argument('--version')
    parser.add_argument('--date')
    args = parser.parse_args(argv)
    if (args.version is None) != (args.date is None):
        parser.error('--version and --date go together')
    if args.version and not (VERSION.match(args.version) and DATE.match(args.date)):
        parser.error('--version is x.y.z and --date is YYYY-MM-DD')
    try:
        found = fragments(args.changes)
        if args.check:
            print(f'{len(found)} changelog fragment(s) OK')
            return 0
        result = assemble(args.changelog.read_text(encoding='utf-8'), found,
                          args.version, args.date)
    except FragmentError as e:
        print(e, file=sys.stderr)
        return 1
    if not args.write:
        sys.stdout.write(result)
        return 0
    args.changelog.write_text(result, encoding='utf-8')
    for _, name, _ in found:
        (args.changes / name).unlink()
    print(f'{len(found)} fragment(s) assembled into {args.changelog}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
