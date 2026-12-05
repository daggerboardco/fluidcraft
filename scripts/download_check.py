"""The download check after a release is published (docs/adr/0022, steps 6 and 7;
.github/workflows/download-check.yml): install the PUBLISHED release the way a user
does, then (in the workflow) set up the solver and solve the install test's small case.

    download_check.py version --version V | --tag vV     [--github-output FILE]
    download_check.py install --version V --home DIR [--readme README.md]
                              [--shots DIR] [--seconds 15]
    download_check.py aur --srcinfo fluidcraft-bin/.SRCINFO --version V

`version`: V must be a release version (no pre-release part); writes `version=V`.

`install` runs the README's Ubuntu command, exactly as the README shows it
(`wget -qO- https://github.com/<repo>/releases/download/vV/install.sh | sh`), and
fails if the README names another version. It runs with a user's environment only:
HOME, PATH and LANG. No FLUIDCRAFT_* test variable (so the script reads GitHub's
release and checks it with its built-in key) and no GitHub token reach it. It
passes when the install says it checked the release's signature (with the real
public key: a release without one fails here) and installed version V, the AppImage
and the menu entry are in place, and the installed app's own command-line program
says it is version V. With --shots it then starts the app by its menu entry on the
display there is (xvfb-run in CI), as install_test.py does.

`aur` checks that the AUR's fluidcraft-bin recipe (its .SRCINFO, from
`git clone https://aur.archlinux.org/fluidcraft-bin.git`) is version V, before it is
built: the README's Arch commands install whatever the AUR has.
"""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import install_solve
import install_test
import update_manifest

ROOT = Path(__file__).resolve().parent.parent
RELEASE = re.compile(r'^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$')
COMMAND = re.compile(r'^wget -qO- https://github\.com/' + re.escape(update_manifest.REPO)
                     + r'/releases/download/v(?P<version>[^/\s]+)/install\.sh \| sh$')
# What a user's terminal passes on; nothing else reaches the install.
USER_ENV = ('HOME', 'PATH', 'LANG')


class Failed(Exception):
    """What the download check found wrong."""


def release_version(version):
    """`version` (or `v<version>`) if it is a release version."""
    version = version.removeprefix('v')
    if not RELEASE.match(version):
        raise Failed(f'`{version}` is not a release version (major.minor.patch, no '
                     'pre-release part)')
    return version


def readme_command(readme, version):
    """The README's one Ubuntu install command; it must name `version`."""
    found = [m for m in map(COMMAND.match, readme.splitlines()) if m]
    if len(found) != 1:
        raise Failed(f'the README has {len(found)} install commands of the form '
                     f'`wget -qO- …/releases/download/v<version>/install.sh | sh`, not one')
    if found[0]['version'] != version:
        raise Failed(f'the README\'s command installs from v{found[0]["version"]}, not '
                     f'v{version}')
    return found[0].group(0)


def user_env(home, environ=os.environ):
    env = {k: environ[k] for k in USER_ENV if k in environ}
    env.setdefault('LANG', 'C.UTF-8')
    env['HOME'] = str(home)
    return env


def install(command, home):
    print(f'$ {command}', flush=True)
    run = subprocess.run(['sh', '-c', command], env=user_env(home), stdin=subprocess.DEVNULL,
                         capture_output=True, text=True, timeout=1800)
    print(run.stdout + run.stderr, end='', flush=True)
    print(f'  (exit {run.returncode})', flush=True)
    return run


def check_installed(run, version, home):
    if run.returncode != 0:
        raise Failed(f'the install failed (exit {run.returncode})')
    if "Checked the release's signature." not in run.stdout:
        raise Failed('the install did not check the release\'s signature with the built-in '
                     'public key')
    if f'Fluidcraft {version} is installed' not in run.stdout:
        raise Failed(f'the install did not install Fluidcraft {version} (is v{version} the '
                     'latest release?)')
    if 'needs FUSE' in run.stdout:
        raise Failed('the install found no setuid FUSE helper on this system')
    image = install_test.installed_appimage(home)
    if image.is_symlink() or not image.is_file() or not os.access(image, os.X_OK):
        raise Failed(f'{image} is not an executable file')
    entry = install_test.menu_entry(home)
    if not entry.is_file() or install_test.exec_path(entry) != image:
        raise Failed(f'the menu entry {entry} does not start {image}')


def app_version(image):
    """What the installed AppImage's command-line program says its version is."""
    with tempfile.TemporaryDirectory(prefix='fluidcraft-download-check-') as tmp:
        try:
            program = install_solve.extract_cli(image, tmp)
        except install_solve.Failed as e:
            raise Failed(str(e))
        run = subprocess.run([str(program), '--version'], capture_output=True, text=True,
                             stdin=subprocess.DEVNULL, timeout=60)
    return run.stdout.strip()


def srcinfo_version(text):
    """`pkgver-pkgrel` of a .SRCINFO, or None."""
    fields = dict(line.strip().split(' = ', 1) for line in text.splitlines()
                  if ' = ' in line)
    if 'pkgver' not in fields:
        return None
    return fields['pkgver'], fields.get('pkgrel')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    v = commands.add_parser('version', help='check the version and write it for the workflow')
    which = v.add_mutually_exclusive_group(required=True)
    which.add_argument('--version')
    which.add_argument('--tag')
    v.add_argument('--github-output', type=Path, default=os.environ.get('GITHUB_OUTPUT') or None)
    i = commands.add_parser('install', help="install with the README's command")
    i.add_argument('--version', required=True)
    i.add_argument('--home', type=Path, required=True)
    i.add_argument('--readme', type=Path, default=ROOT / 'README.md')
    i.add_argument('--shots', type=Path, help='start the app and keep a screenshot here')
    i.add_argument('--seconds', type=float, default=15)
    a = commands.add_parser('aur', help="check the AUR recipe's version")
    a.add_argument('--srcinfo', type=Path, required=True)
    a.add_argument('--version', required=True)
    args = parser.parse_args(argv)

    try:
        if args.command == 'version':
            given = args.version if args.version is not None else args.tag
            if args.tag is not None and not args.tag.startswith('v'):
                raise Failed(f'the tag `{args.tag}` does not start with v')
            version = release_version(given)
            print(f'Version {version}')
            if args.github_output:
                with open(args.github_output, 'a') as out:
                    out.write(f'version={version}\n')
            return 0
        if args.command == 'aur':
            if not args.srcinfo.is_file():
                raise Failed('the AUR has no fluidcraft-bin recipe (the clone has no '
                             '.SRCINFO): push the package first')
            found = srcinfo_version(args.srcinfo.read_text())
            if found is None or found[0] != release_version(args.version):
                raise Failed(f'the AUR\'s fluidcraft-bin is '
                             f'{"-".join(filter(None, found or ())) or "of no version"}, '
                             f'not {args.version}: push the release\'s recipe first')
            print(f'PASS  the AUR\'s fluidcraft-bin is {"-".join(filter(None, found))}')
            return 0

        version = release_version(args.version)
        home = args.home.resolve()
        image = install_test.installed_appimage(home)
        if image.exists() or image.is_symlink():
            raise Failed(f'{home} already holds an install; use a clean home folder')
        command = readme_command(args.readme.read_text(), version)
        print("== the README's command installs the published release", flush=True)
        check_installed(install(command, home), version, home)
        said = app_version(image)
        if version not in said.split():
            raise Failed(f'the installed app says `{said}`, not version {version}')
        print(f"PASS  the README's command installed Fluidcraft {version} with its "
              f'signature checked ({said})', flush=True)
        if args.shots:
            return install_test.start_from_menu_entry(
                home, args.shots / 'download-check-ubuntu.png', args.seconds)
        return 0
    except Failed as failure:
        print(f'FAIL  {failure}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
