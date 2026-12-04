"""The binary archive for the AUR package holds both programs, the menu entry and the icons."""
import contextlib
import io
from pathlib import Path
import tarfile
import tempfile
import unittest

import linux_archive

ROOT = Path(__file__).resolve().parent.parent
TOP = 'fluidcraft-0.1.0-x86_64'


class Archive(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.bin_dir = self.dir / 'release'
        self.bin_dir.mkdir()
        for name in ('fluidcraft', 'fluidcraft-gui'):
            (self.bin_dir / name).write_bytes(b'\x7fELF ' + name.encode())
            (self.bin_dir / name).chmod(0o700)
        self.out = self.dir / 'dist'

    def run_script(self, *extra):
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = linux_archive.main(['--bin-dir', str(self.bin_dir), '--out', str(self.out),
                                       '--version', '0.1.0', *extra])
        return code, stdout.getvalue(), stderr.getvalue()

    def members(self, path):
        with tarfile.open(path) as tar:
            return {m.name: m for m in tar.getmembers()}

    def test_holds_both_programs_the_menu_entry_and_icons_in_a_usr_tree(self):
        code, out, _ = self.run_script()
        self.assertEqual(code, 0)
        archive = self.out / f'{TOP}.tar.gz'
        self.assertEqual(out.strip(), str(archive))
        members = self.members(archive)
        for name in ('fluidcraft', 'fluidcraft-gui'):
            member = members[f'{TOP}/usr/bin/{name}']
            self.assertEqual(member.mode, 0o755)
        with tarfile.open(archive) as tar:
            gui = tar.extractfile(f'{TOP}/usr/bin/fluidcraft-gui').read()
            desktop = tar.extractfile(
                f'{TOP}/usr/share/applications/fluidcraft-gui.desktop').read()
        self.assertEqual(gui, b'\x7fELF fluidcraft-gui')
        self.assertEqual(desktop, (ROOT / 'packaging/linux/fluidcraft-gui.desktop').read_bytes())
        for size in (32, 64, 128, 256, 512):
            self.assertIn(f'{TOP}/usr/share/icons/hicolor/{size}x{size}/apps/fluidcraft-gui.png',
                          members)
        self.assertIn(f'{TOP}/usr/share/icons/hicolor/scalable/apps/fluidcraft-gui.svg', members)
        self.assertIn(f'{TOP}/usr/share/licenses/fluidcraft/LICENSE', members)
        self.assertIn(f'{TOP}/usr/share/licenses/fluidcraft/LICENSES/DEPENDENCIES.md', members)
        for member in members.values():
            self.assertEqual((member.uid, member.gid, member.uname, member.gname),
                             (0, 0, 'root', 'root'))

    def test_the_same_input_gives_the_same_bytes(self):
        self.run_script()
        first = (self.out / f'{TOP}.tar.gz').read_bytes()
        (self.out / f'{TOP}.tar.gz').unlink()
        self.run_script()
        self.assertEqual((self.out / f'{TOP}.tar.gz').read_bytes(), first)

    def test_a_missing_program_writes_nothing_and_says_which(self):
        (self.bin_dir / 'fluidcraft-gui').unlink()
        code, _, err = self.run_script()
        self.assertEqual(code, 1)
        self.assertIn('fluidcraft-gui', err)
        self.assertFalse((self.out / f'{TOP}.tar.gz').exists())

    def test_the_version_defaults_to_cargo_toml(self):
        self.assertRegex(linux_archive.cargo_version(), r'^\d+\.\d+\.\d+')


if __name__ == '__main__':
    unittest.main()
