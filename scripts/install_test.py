"""The install test on Ubuntu (docs/adr/0020): install Fluidcraft from CI's own
release files the way a user does, and refuse tampered ones.

    xvfb-run -a -s '-screen 0 1280x800x24' \\
        python3 install_test.py --dist dist --home "$HOME" --shots shots

`dist` holds the release files (packaging/linux/build.sh: the AppImage). The
test signs a latest.json for it with a throwaway key made for this run (the
release key never reaches CI), writes a test install.sh from this commit's
template with that key and each folder's address put in (install_script.py
--test-key: the shipped script reads no variables that change either), and
serves three release folders from this computer:
  tampered-appimage/  a signed latest.json, but the AppImage was changed after it;
  tampered-manifest/  a changed AppImage, and latest.json changed to match it
                      after it was signed;
  release/            the files as built.
For each it runs the README's command, `wget -qO- …/install.sh | sh`, against
that folder's install.sh. The first two must be refused with nothing installed;
the third must install with its signature checked, and again in the same
place. Then the app is started by its menu entry's command, must still be
running after --seconds, and a screenshot is kept.

`--home` is the home folder to install into; it must not hold an install yet.
Later steps (setting up the solver, the pipe example) use the installed
AppImage, `installed_appimage(home)`.

The command runs with curl left off PATH, as on Ubuntu's desktop, so the script
downloads with wget too.

Needs OpenSSL 3.5 or newer (ML-DSA-87), wget and, for the start, a display.
"""
import argparse
import datetime
import functools
import hashlib
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading

import check_app_starts
import install_script
import update_manifest

NAME = 'Fluidcraft.AppImage'


class Failed(Exception):
    """What the install test found wrong."""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def installed_appimage(home):
    return Path(home) / 'Applications' / NAME


def menu_entry(home):
    data = os.environ.get('XDG_DATA_HOME', '')
    data = Path(data) if data.startswith('/') else Path(home) / '.local' / 'share'
    return data / 'applications' / 'fluidcraft.desktop'


def exec_path(entry):
    """The program the menu entry's Exec key starts: one double-quoted path,
    with the desktop entry escapes undone."""
    for line in entry.read_text().splitlines():
        if line.startswith('Exec='):
            value = line[len('Exec='):]
            if not (value.startswith('"') and value.endswith('"')):
                raise Failed(f'the menu entry Exec is not one quoted path: {value}')
            value = value[1:-1].replace('\\\\', '\\')  # the string escape
            out, i = '', 0
            while i < len(value):  # the quoting escapes, then %%
                if value[i] == '\\' and i + 1 < len(value):
                    i += 1
                out += value[i]
                i += 1
            return Path(out.replace('%%', '%'))
    raise Failed(f'{entry} has no Exec line')


def release_folder(site, name, url, image, version, keys, change=None):
    """A folder of release files: a test install.sh reading this folder with the
    throwaway public key, the AppImage and a signed latest.json, then
    `change(folder, manifest)` to tamper with it."""
    folder = site / name
    folder.mkdir()
    (folder / 'install.sh').write_text(install_script.render(
        install_script.TEMPLATE.read_text(encoding='utf-8'),
        (keys / 'public.pem').read_text(encoding='utf-8'),
        install_script.ICON.read_text(encoding='utf-8'), f'{url}/{name}'))
    listed = folder / image.name
    shutil.copy(image, listed)
    manifest = update_manifest.manifest(version, datetime.date.today().isoformat(),
                                        'Install test.', [listed], f'{url}/{name}')
    path = folder / 'latest.json'
    path.write_text(json.dumps(manifest, indent=2) + '\n')
    update_manifest.sign(path, keys / 'key.pem')
    if change:
        change(folder, manifest)
    return f'{url}/{name}'


def flip_last_byte(path):
    data = bytearray(path.read_bytes())
    data[-1] ^= 0xFF
    path.write_bytes(bytes(data))
    return bytes(data)


def tamper_appimage(folder, manifest):
    flip_last_byte(folder / manifest['downloads'][0]['name'])


def tamper_manifest(folder, manifest):
    changed = flip_last_byte(folder / manifest['downloads'][0]['name'])
    manifest['downloads'][0]['sha256'] = hashlib.sha256(changed).hexdigest()
    (folder / 'latest.json').write_text(json.dumps(manifest, indent=2) + '\n')


def without_curl(folder):
    """A PATH of links to every program on PATH but curl: Ubuntu's desktop
    has wget and not curl."""
    folder.mkdir(parents=True, exist_ok=True)
    for directory in os.environ.get('PATH', '/usr/bin:/bin').split(':'):
        if not os.path.isdir(directory):
            continue
        for name in os.listdir(directory):
            link, target = folder / name, Path(directory) / name
            if name == 'curl' or link.exists() or link.is_symlink():
                continue
            if target.is_file() and os.access(target, os.X_OK):
                link.symlink_to(target)
    return str(folder)


def run_install(base, home):
    """The README's command, against the release folder `base`, without curl."""
    env = {k: v for k, v in os.environ.items() if not k.startswith('FLUIDCRAFT_')}
    with tempfile.TemporaryDirectory() as folder:
        env.update(HOME=str(home), PATH=without_curl(Path(folder) / 'bin'))
        run = subprocess.run(['sh', '-c', 'wget -qO- "$1" | sh', 'install', f'{base}/install.sh'],
                             env=env, capture_output=True, text=True, timeout=600)
    print(f'$ wget -qO- {base}/install.sh | sh   (no curl; exit {run.returncode})')
    print(run.stdout + run.stderr, end='', flush=True)
    return run


def expect_refused(run, words, home):
    if run.returncode == 0:
        raise Failed(f'the install was not refused (expected: {words})')
    if words not in run.stderr or 'Nothing was installed' not in run.stderr:
        raise Failed(f'the refusal does not say "{words}" and "Nothing was installed"')
    folder = installed_appimage(home).parent
    if folder.exists() and any(folder.iterdir()):
        raise Failed(f'the refused install left files in {folder}: {sorted(folder.iterdir())}')
    if menu_entry(home).exists():
        raise Failed('the refused install wrote a menu entry')


def expect_installed(run, image, version, home):
    if run.returncode != 0:
        raise Failed(f'the install failed (exit {run.returncode})')
    for words in ("Checked the release's signature.", f'Fluidcraft {version} is installed'):
        if words not in run.stdout:
            raise Failed(f'the install did not say "{words}"')
    if 'needs FUSE' in run.stdout:
        raise Failed('the install found no setuid FUSE helper on this system')
    installed = installed_appimage(home)
    if installed.is_symlink() or not installed.is_file():
        raise Failed(f'{installed} is not a file')
    if installed.read_bytes() != image.read_bytes():
        raise Failed(f'{installed} is not the released AppImage')
    if not os.access(installed, os.X_OK):
        raise Failed(f'{installed} is not executable')
    leftovers = sorted(p.name for p in installed.parent.iterdir() if p.name != NAME)
    if leftovers:
        raise Failed(f'the install left other files next to the AppImage: {leftovers}')
    entry = menu_entry(home)
    if exec_path(entry) != installed:
        raise Failed(f'the menu entry starts {exec_path(entry)}, not {installed}')
    if shutil.which('desktop-file-validate'):
        checked = subprocess.run(['desktop-file-validate', str(entry)],
                                 capture_output=True, text=True)
        if checked.returncode != 0:
            raise Failed(f'desktop-file-validate: {checked.stdout}{checked.stderr}')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--dist', type=Path, required=True, help='the release files')
    parser.add_argument('--home', type=Path, required=True, help='the home folder to install into')
    parser.add_argument('--shots', type=Path, required=True, help='where to keep the screenshot')
    parser.add_argument('--seconds', type=float, default=15)
    parser.add_argument('--no-start', action='store_true', help='install only (no display)')
    args = parser.parse_args(argv)

    images = sorted(args.dist.glob('Fluidcraft-*-x86_64.AppImage'))
    if len(images) != 1:
        print(f'install_test: {args.dist} must hold one Fluidcraft-<version>-x86_64.AppImage',
              file=sys.stderr)
        return 2
    image = images[0]
    version = image.name[len('Fluidcraft-'):-len('-x86_64.AppImage')]
    home = args.home.resolve()
    if installed_appimage(home).exists() or installed_appimage(home).is_symlink():
        print(f'install_test: {home} already holds an install; use a clean home folder',
              file=sys.stderr)
        return 2
    if not update_manifest.supports_ml_dsa():
        print('install_test: needs OpenSSL 3.5 or newer (ML-DSA-87) to sign and check the '
              'test release', file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        update_manifest.throwaway_key(tmp / 'keys')
        site = tmp / 'site'
        site.mkdir()
        handler = functools.partial(Quiet, directory=str(site))
        server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f'http://127.0.0.1:{server.server_address[1]}'
        try:
            folders = {name: release_folder(site, name, url, image, version, tmp / 'keys',
                                            change)
                       for name, change in (('tampered-appimage', tamper_appimage),
                                            ('tampered-manifest', tamper_manifest),
                                            ('release', None))}
            steps = (
                ('a tampered AppImage is refused', lambda: expect_refused(
                    run_install(folders['tampered-appimage'], home),
                    "didn't match the SHA-256", home)),
                ('a tampered latest.json is refused', lambda: expect_refused(
                    run_install(folders['tampered-manifest'], home),
                    "doesn't match its signature", home)),
                ('the release installs', lambda: expect_installed(
                    run_install(folders['release'], home), image, version, home)),
                ('running it again installs in the same place', lambda: expect_installed(
                    run_install(folders['release'], home), image, version, home)),
            )
            for name, step in steps:
                print(f'== {name}', flush=True)
                step()
                print(f'PASS  {name}', flush=True)
        except Failed as failure:
            print(f'FAIL  {name}: {failure}', file=sys.stderr)
            return 1
        finally:
            server.shutdown()
            server.server_close()

    if args.no_start:
        return 0
    return start_from_menu_entry(home, args.shots / 'install-test-ubuntu.png', args.seconds)


def start_from_menu_entry(home, shot, seconds):
    """Starts the installed app by its menu entry's command with HOME = `home`; it must
    still run after `seconds`. Keeps a screenshot. Returns the exit status (0 = it ran)."""
    print('== the app starts from its menu entry', flush=True)
    program = exec_path(menu_entry(home))
    env_home = os.environ.get('HOME')
    os.environ['HOME'] = str(home)
    try:
        code = check_app_starts.main(['--seconds', str(seconds),
                                      '--screenshot', str(shot), '--', str(program)])
    finally:
        if env_home is not None:
            os.environ['HOME'] = env_home
    print(f'{"PASS" if code == 0 else "FAIL"}  the app starts from its menu entry', flush=True)
    return code


if __name__ == '__main__':
    sys.exit(main())
