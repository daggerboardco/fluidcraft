"""The Arch solver package's recipe (packaging/aur/openfoam14-bin): its pins
and its library check, which must fail when a library is missing."""
import hashlib
import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

PACKAGE = Path(__file__).resolve().parent.parent / 'packaging' / 'aur' / 'openfoam14-bin'
PKGBUILD = PACKAGE / 'PKGBUILD'
CHECK = PACKAGE / 'check-libraries.sh'


def sha256sums(text):
    """The recipe's sha256sums, in source order."""
    block = re.search(r"^sha256sums=\(([^)]*)\)", text, re.M).group(1)
    return re.findall(r"'([0-9a-f]{64})'", block)


class Recipe(unittest.TestCase):
    def test_the_library_check_is_pinned_by_its_sha256(self):
        text = PKGBUILD.read_text()
        sums = sha256sums(text)
        self.assertEqual(len(sums), 2)
        self.assertEqual(sums[1], hashlib.sha256(CHECK.read_bytes()).hexdigest(),
                         'check-libraries.sh changed: update its sha256 in the PKGBUILD')

    @unittest.skipUnless(shutil.which('makepkg'), 'needs makepkg (Arch)')
    def test_srcinfo_is_up_to_date(self):
        # The AUR reads .SRCINFO; it must say what the PKGBUILD says.
        made = subprocess.run(['makepkg', '--printsrcinfo'], cwd=PACKAGE, check=True,
                              capture_output=True, text=True).stdout
        self.assertEqual((PACKAGE / '.SRCINFO').read_text(), made,
                         'run makepkg --printsrcinfo > .SRCINFO in packaging/aur/openfoam14-bin')


def elf_needing(folder, name, library, search=()):
    """A small shared library `name` in `folder` that links `library`,
    found in `folder` or `search` when it is built."""
    cc = shutil.which('cc') or shutil.which('gcc')
    source = folder / f'{name}.c'
    source.write_text('int f(void) { return 0; }\n')
    folders = [f'-L{f}' for f in (folder, *search)]
    # --no-as-needed: the library is linked though nothing of it is used.
    subprocess.run([cc, '-shared', '-fPIC', '-o', str(folder / name), str(source), *folders,
                    '-Wl,--no-as-needed', f'-l:{library}'], check=True)
    source.unlink()


@unittest.skipUnless(shutil.which('cc') or shutil.which('gcc'), 'needs a C compiler')
class LibraryCheck(unittest.TestCase):
    def tree(self):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        lib = root / 'platforms' / 'linux64GccDPInt32Opt' / 'lib'
        for folder in (lib / 'openmpi-system', lib / 'dummy', root / 'bin'):
            folder.mkdir(parents=True)
        (root / 'bin' / 'foamRun').write_text('#!/bin/sh\n')  # scripts are skipped
        return root, lib

    def check(self, root):
        return subprocess.run(['bash', str(CHECK), str(root)], capture_output=True, text=True)

    def test_libraries_found_on_the_bashrc_path_pass(self):
        root, lib = self.tree()
        # libPstream in openmpi-system and a stub only in dummy, as the
        # Ubuntu package has them.
        elf_needing(lib / 'openmpi-system', 'libPstream.so', 'libc.so.6')
        elf_needing(lib / 'dummy', 'libmetisDecomp.so', 'libc.so.6')
        elf_needing(lib, 'libfiniteVolume.so', 'libmetisDecomp.so', [lib / 'dummy'])
        elf_needing(lib, 'libparallel.so', 'libPstream.so', [lib / 'openmpi-system'])
        result = self.check(root)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('all 4 programs and libraries find their libraries', result.stdout)

    def test_a_missing_library_fails_and_is_named(self):
        root, lib = self.tree()
        gone = lib / 'libgone.so.40'
        elf_needing(lib, 'libgone.so.40', 'libc.so.6')
        elf_needing(lib, 'libsolver.so', 'libgone.so.40')
        gone.unlink()
        result = self.check(root)
        self.assertEqual(result.returncode, 1)
        self.assertIn('platforms/linux64GccDPInt32Opt/lib/libsolver.so:', result.stderr)
        self.assertIn('libgone.so.40 => not found', result.stderr)
        self.assertIn('1 of 1 files need libraries', result.stderr)

    def test_an_empty_tree_fails(self):
        root, _ = self.tree()
        result = self.check(root)
        self.assertEqual(result.returncode, 2)
        result = self.check(root / 'nothing-here')
        self.assertEqual(result.returncode, 2)


if __name__ == '__main__':
    unittest.main()
