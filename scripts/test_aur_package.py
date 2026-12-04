"""The AUR package fluidcraft-bin, written from a set of release files: its
version, download address and pinned SHA-256, its .SRCINFO, and (where
makepkg is there) the package it builds."""
import contextlib
import hashlib
import io
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import unittest

import aur_package
import linux_archive

VERSION = '0.1.0'
NAME = f'fluidcraft-{VERSION}-x86_64.tar.gz'
GITHUB = f'https://github.com/daggerboardco/fluidcraft/releases/download/v{VERSION}/{NAME}'


def srcinfo(text):
    """.SRCINFO as {key: [values]} for the pkgbase section."""
    values = {}
    for line in text.split('\n\n')[0].splitlines():
        key, _, value = line.strip().partition(' = ')
        values.setdefault(key, []).append(value)
    return values


class Release(unittest.TestCase):
    """A release files folder holding a binary archive built from stand-in programs."""

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)
        self.dist = self.dir / 'dist'
        self.out = self.dir / 'aur'
        self.archive = self.release(VERSION)

    def release(self, version, programs=None):
        bin_dir = self.dir / f'bin-{version}'
        bin_dir.mkdir()
        for name in linux_archive.PROGRAMS:
            program = bin_dir / name
            program.write_text((programs or {}).get(name, f'#!/bin/sh\necho {name} {version}\n'))
            program.chmod(0o755)
        archive = linux_archive.write_archive(bin_dir, self.dist, version)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        with open(self.dist / 'SHA256SUMS', 'a') as sums:
            sums.write(f'{digest}  {archive.name}\n')
        return archive

    def run_script(self, *extra):
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = aur_package.main(['--dist', str(self.dist), '--out', str(self.out), *extra])
        return code, stdout.getvalue(), stderr.getvalue()

    def written(self):
        return (self.out / 'PKGBUILD').read_text(), (self.out / '.SRCINFO').read_text()

    def assert_refused(self, why, *extra):
        code, _, err = self.run_script(*extra)
        self.assertEqual(code, 1)
        self.assertIn(why, err)
        self.assertIn('Nothing was written.', err)
        self.assertFalse((self.out / 'PKGBUILD').exists())
        self.assertFalse((self.out / '.SRCINFO').exists())


class Filling(Release):
    def test_pins_the_release_version_address_and_sha256(self):
        code, out, err = self.run_script()
        self.assertEqual(code, 0, err)
        self.assertIn(str(self.out / 'PKGBUILD'), out)
        pkgbuild, info = self.written()
        digest = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        self.assertIn(f'pkgver={VERSION}\n', pkgbuild)
        self.assertIn('pkgrel=1\n', pkgbuild)
        self.assertIn(f"sha256sums=('{digest}')\n", pkgbuild)
        # The PKGBUILD names the version through $pkgver, as AUR packages do.
        self.assertIn('source=("https://github.com/daggerboardco/fluidcraft/releases/download/'
                      'v${pkgver}/fluidcraft-${pkgver}-x86_64.tar.gz")\n', pkgbuild)
        self.assertNotRegex(pkgbuild, r'@[A-Z0-9_]+@')
        values = srcinfo(info)
        self.assertEqual(values['pkgbase'], ['fluidcraft-bin'])
        self.assertEqual(values['pkgver'], [VERSION])
        self.assertEqual(values['pkgrel'], ['1'])
        self.assertEqual(values['source'], [GITHUB])
        self.assertEqual(values['sha256sums'], [digest])
        self.assertTrue(info.endswith('\npkgname = fluidcraft-bin\n'))

    def test_ci_and_the_release_differ_only_in_the_address(self):
        url = f'file://{self.dist.resolve()}/{NAME}'
        self.assertEqual(self.run_script('--url', url)[0], 0)
        ci = self.written()
        self.assertEqual(self.run_script()[0], 0)
        release = self.written()
        for ci_text, release_text in zip(ci, release):
            ci_lines, release_lines = ci_text.splitlines(), release_text.splitlines()
            changed = [(a, b) for a, b in zip(ci_lines, release_lines) if a != b]
            self.assertEqual(len(ci_lines), len(release_lines))
            self.assertEqual(len(changed), 1, changed)
            self.assertTrue(changed[0][0].lstrip().startswith('source'))
        self.assertEqual(srcinfo(ci[1])['source'], [url])

    def test_a_package_release_number_can_be_raised(self):
        self.assertEqual(self.run_script('--pkgrel', '2')[0], 0)
        self.assertEqual(srcinfo(self.written()[1])['pkgrel'], ['2'])

    def test_the_package_provides_and_conflicts_with_fluidcraft(self):
        self.assertEqual(self.run_script()[0], 0)
        values = srcinfo(self.written()[1])
        self.assertEqual(values['provides'], ['fluidcraft'])
        self.assertEqual(values['conflicts'], ['fluidcraft'])
        self.assertEqual(values['arch'], ['x86_64'])
        self.assertEqual(values['license'], ['Apache-2.0'])

    def test_the_solver_is_optional(self):
        # Set up solver installs it; a solver built from source works too.
        self.assertEqual(self.run_script()[0], 0)
        values = srcinfo(self.written()[1])
        self.assertNotIn('openfoam14-bin', values['depends'])
        self.assertIn('openfoam14-bin: the solver (Set up solver installs it)',
                      values['optdepends'])


class Refusing(Release):
    def test_an_archive_that_does_not_match_sha256sums(self):
        with open(self.archive, 'ab') as archive:
            archive.write(b'x')
        self.assert_refused(f'{NAME} does not match SHA256SUMS')

    def test_an_archive_sha256sums_does_not_list(self):
        (self.dist / 'SHA256SUMS').write_text(f'{"0" * 64}  something-else.tar.gz\n')
        self.assert_refused(f'SHA256SUMS does not list {NAME}')

    def test_no_sha256sums(self):
        (self.dist / 'SHA256SUMS').unlink()
        self.assert_refused('no SHA256SUMS')

    def test_no_archive_or_two(self):
        self.release('0.2.0')
        self.assert_refused('expected one fluidcraft-<version>-x86_64.tar.gz')
        for archive in self.dist.glob('*.tar.gz'):
            archive.unlink()
        self.assert_refused('found none')

    def test_a_pre_release(self):
        self.archive.unlink()
        self.release('0.2.0-rc.1')
        self.assert_refused('version 0.2.0-rc.1 is not a package version')

    def test_an_address_that_is_not_https(self):
        self.assert_refused('must be https://', '--url', GITHUB.replace('https:', 'http:'))

    def test_an_address_for_another_file(self):
        self.assert_refused(f'must end in /{NAME}', '--url', GITHUB + '.old')

    def test_an_address_a_pkgbuild_can_not_hold(self):
        self.assert_refused('can not hold', '--url',
                            f'https://example.org/$(touch x)/{NAME}')

    def test_a_package_release_that_is_not_a_number(self):
        self.assert_refused('pkgrel must be a whole number', '--pkgrel', '0')


@unittest.skipUnless(shutil.which('makepkg'), 'needs makepkg (Arch)')
class Makepkg(Release):
    def makepkg(self, *args):
        env = {**os.environ, 'PKGDEST': str(self.out), 'SRCDEST': str(self.out),
               'BUILDDIR': str(self.out / 'build'), 'PKGEXT': '.pkg.tar'}
        return subprocess.run(['makepkg', *args], cwd=self.out, env=env,
                              capture_output=True, text=True)

    def test_srcinfo_is_what_makepkg_prints(self):
        self.assertEqual(self.run_script()[0], 0)
        made = self.makepkg('--printsrcinfo')
        self.assertEqual(made.returncode, 0, made.stderr)
        self.assertEqual(self.written()[1], made.stdout)

    @unittest.skipUnless(shutil.which('fakeroot'), 'needs fakeroot')
    def test_the_package_installs_everything_under_usr(self):
        url = f'file://{self.dist.resolve()}/{NAME}'
        self.assertEqual(self.run_script('--url', url)[0], 0)
        # -d: the dependencies needn't be installed to build it.
        made = self.makepkg('-d', '--noconfirm')
        self.assertEqual(made.returncode, 0, made.stderr)
        package = self.out / f'fluidcraft-bin-{VERSION}-1-x86_64.pkg.tar'
        with tarfile.open(package) as tar:
            members = {m.name: m for m in tar.getmembers() if not m.name.startswith('.')}
            gui = tar.extractfile('usr/bin/fluidcraft-gui').read()
        # The update button tells a copy under /usr to update with pacman.
        self.assertTrue(members)
        self.assertEqual([name for name in members if not name.startswith('usr')], [])
        for name in ('fluidcraft', 'fluidcraft-gui'):
            self.assertEqual(members[f'usr/bin/{name}'].mode, 0o755)
        self.assertEqual(gui, b'#!/bin/sh\necho fluidcraft-gui 0.1.0\n')
        self.assertIn('usr/share/applications/fluidcraft-gui.desktop', members)
        self.assertIn('usr/share/icons/hicolor/scalable/apps/fluidcraft-gui.svg', members)
        self.assertIn('usr/share/icons/hicolor/256x256/apps/fluidcraft-gui.png', members)
        # Arch keeps the licences under the package's name.
        self.assertIn('usr/share/licenses/fluidcraft-bin/LICENSE', members)
        self.assertIn('usr/share/licenses/fluidcraft-bin/LICENSES/DEPENDENCIES.md', members)
        self.assertFalse(any(name.startswith('usr/share/licenses/fluidcraft/')
                             for name in members))
        for member in members.values():
            self.assertEqual((member.uid, member.gid), (0, 0), member.name)

    def test_makepkg_refuses_an_archive_that_is_not_the_pinned_one(self):
        url = f'file://{self.dist.resolve()}/{NAME}'
        self.assertEqual(self.run_script('--url', url)[0], 0)
        with open(self.archive, 'ab') as archive:
            archive.write(b'x')
        made = self.makepkg('-d', '--noconfirm', '--nobuild')
        self.assertNotEqual(made.returncode, 0)
        self.assertRegex(made.stdout + made.stderr, re.compile('validity check|FAILED'))


if __name__ == '__main__':
    unittest.main()
