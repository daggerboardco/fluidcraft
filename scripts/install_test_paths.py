"""Whether a pull request or a push runs the start and install tests (docs/adr/0020).

    install_test_paths.py --base SHA --head SHA [--always] [--github-output FILE]

Every pull request builds the release files (.github/workflows/package.yml); the
start check and the install tests, which take many minutes and download from
openfoam.org, run only when the change touches packaging, the install script,
solver setup, the install test's own scripts and case, or the workflows. This
reads the files changed between --base and --head (every commit in between) and
writes `test=true` or `test=false` to GITHUB_OUTPUT. With --always, or when the
base is missing, all zeros (a new branch) or not in the history, every test runs.

The list below is the one place these paths are named.
"""
import argparse
import os
import subprocess
import sys

# A name ending in `/` matches everything under that folder; any other name
# matches that one file.
PATHS = (
    '.github/workflows/',
    'packaging/',
    'Cargo.toml',
    'data/update-key.pem',
    'data/openfoam-org.asc',
    'scripts/linux_archive.py',
    'scripts/check_app_starts.py',
    'scripts/install_script.py',
    'scripts/install_test.py',
    'scripts/install_test_paths.py',
    'scripts/install_solve.py',
    'scripts/aur_package.py',
    'scripts/update_manifest.py',
    'tests/fixtures/install-pipe/',
    'src/solver_setup.rs',
    'src/solver_setup_tests.rs',
    'src/solver_setup_arch_tests.rs',
    'src/bin/gui/solver_setup.rs',
    'src/launch.rs',
)


def matches(name):
    return any(name.startswith(p) if p.endswith('/') else name == p for p in PATHS)


def runs_tests(changed):
    return any(matches(name) for name in changed)


def changed_files(repo, base, head):
    """The files changed between base and head, or None when base can't be used."""
    if not base or set(base) == {'0'}:
        return None
    known = subprocess.run(['git', '-C', repo, 'cat-file', '-e', f'{base}^{{commit}}'],
                           capture_output=True)
    if known.returncode != 0:
        return None
    diff = subprocess.run(['git', '-C', repo, 'diff', '--name-only', base, head],
                          capture_output=True, text=True, check=True)
    return diff.stdout.split()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--base', default='', help='the commit the change starts from')
    parser.add_argument('--head', default='HEAD', help='the commit under test')
    parser.add_argument('--always', action='store_true', help='run every test')
    parser.add_argument('--repo', default='.', help='the repository (default: here)')
    parser.add_argument('--github-output', default=os.environ.get('GITHUB_OUTPUT'),
                        help='where to write test=true|false (default: $GITHUB_OUTPUT)')
    args = parser.parse_args(argv)
    if args.always:
        test = True
        print('Asked for: every test runs.')
    else:
        changed = changed_files(args.repo, args.base, args.head)
        if changed is None:
            test = True
            print(f'No usable base commit (`{args.base}`): every test runs.')
        else:
            matched = [name for name in changed if matches(name)]
            test = bool(matched)
            if matched:
                print('The start and install tests run for:')
                print('\n'.join(f'  {name}' for name in matched))
            else:
                print(f'{len(changed)} changed file(s), none of them packaging, the install '
                      'script, solver setup or workflows: the start and install tests are skipped.')
    if args.github_output:
        with open(args.github_output, 'a') as out:
            out.write(f'test={"true" if test else "false"}\n')
    return 0


if __name__ == '__main__':
    sys.exit(main())
