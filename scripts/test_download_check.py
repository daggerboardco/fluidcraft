"""The download check's install step, against a stand-in `wget` that hands the README's
command a stand-in install script (nothing reaches GitHub), and its version checks."""
import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest import mock

import download_check
import update_manifest

VERSION = '0.1.0'
URL = (f'https://github.com/{update_manifest.REPO}/releases/download/v{VERSION}/install.sh')
README = f'''# Fluidcraft

### Ubuntu

```bash
wget -qO- {URL} | sh
```
'''

# The stand-in AppImage: `--appimage-extract usr/bin/fluidcraft` writes a program that
# prints `fluidcraft <version>`, as the AppImage runtime and clap's --version do.
APPIMAGE = '''#!/bin/sh
[ "$1 $2" = "--appimage-extract usr/bin/fluidcraft" ] || exit 9
mkdir -p squashfs-root/usr/bin
printf '#!/bin/sh\\necho "fluidcraft %s"\\n' "@APP_VERSION@" > squashfs-root/usr/bin/fluidcraft
chmod +x squashfs-root/usr/bin/fluidcraft
'''


def install_script(said_version, signature=True, app_version=None, fuse=True):
    """A stand-in install.sh: what the real one leaves and says, with these changes."""
    appimage = APPIMAGE.replace('@APP_VERSION@', app_version or said_version)
    checked = ("echo \"Checked the release's signature.\"" if signature else
               "echo \"The release's signature was not checked: no signing key yet.\"")
    return f'''set -e
env > "$HOME/env-seen-by-install"
mkdir -p "$HOME/Applications" "$HOME/.local/share/applications"
cat > "$HOME/Applications/Fluidcraft.AppImage" <<'APPIMAGE'
{appimage}APPIMAGE
chmod +x "$HOME/Applications/Fluidcraft.AppImage"
printf '[Desktop Entry]\\nType=Application\\nName=Fluidcraft\\nExec="%s"\\n' \\
  "$HOME/Applications/Fluidcraft.AppImage" > "$HOME/.local/share/applications/fluidcraft.desktop"
{checked}
echo "Fluidcraft {said_version} is installed as $HOME/Applications/Fluidcraft.AppImage."
{"" if fuse else "echo 'Fluidcraft needs FUSE to start.'"}
'''


class Install(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix='download-check-'))
        self.addCleanup(shutil.rmtree, self.dir)
        self.bin = self.dir / 'bin'
        self.bin.mkdir()
        self.home = self.dir / 'home'
        self.home.mkdir()
        self.readme = self.dir / 'README.md'
        self.readme.write_text(README)
        self.serve(install_script(VERSION))

    def serve(self, script):
        """The stand-in wget prints `script` for the release's install.sh address only."""
        (self.dir / 'install.sh').write_text(script)
        wget = self.bin / 'wget'
        wget.write_text(f'''#!{sys.executable}
import sys
open({str(self.dir / 'wget-args')!r}, 'a').write(' '.join(sys.argv[1:]) + '\\n')
if sys.argv[1:] != ['-qO-', {URL!r}]:
    sys.exit(8)
sys.stdout.write(open({str(self.dir / 'install.sh')!r}).read())
''')
        wget.chmod(0o755)

    def check(self, *args, env=None):
        environ = {'PATH': f'{self.bin}:{os.environ["PATH"]}', 'LANG': 'C.UTF-8',
                   'GH_TOKEN': 'fake-token', 'GITHUB_TOKEN': 'fake-token',
                   'FLUIDCRAFT_RELEASE_URL': 'http://127.0.0.1:1/x',
                   'FLUIDCRAFT_TEST_PUBLIC_KEY': '/tmp/key.pem', **(env or {})}
        out = io.StringIO()
        with mock.patch.dict(os.environ, environ, clear=True), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = download_check.main(['install', '--version', VERSION, '--home',
                                        str(self.home), '--readme', str(self.readme), *args])
        return code, out.getvalue()

    def seen_env(self):
        lines = (self.home / 'env-seen-by-install').read_text().splitlines()
        return dict(line.split('=', 1) for line in lines if '=' in line)

    def test_the_readme_command_installs_the_published_version_with_its_signature_checked(self):
        code, out = self.check()
        self.assertEqual(code, 0, out)
        self.assertIn(f'$ wget -qO- {URL} | sh', out)
        self.assertIn(f'PASS  the README\'s command installed Fluidcraft {VERSION} with its '
                      f'signature checked (fluidcraft {VERSION})', out)
        self.assertEqual((self.dir / 'wget-args').read_text(), f'-qO- {URL}\n')

    def test_the_install_sees_no_test_variables_and_no_github_token(self):
        self.check()
        seen = self.seen_env()
        self.assertFalse([k for k in seen if k.startswith('FLUIDCRAFT_')], seen)
        self.assertNotIn('GH_TOKEN', seen)
        self.assertNotIn('GITHUB_TOKEN', seen)
        self.assertEqual(seen['HOME'], str(self.home))

    def test_an_install_without_a_signature_check_fails(self):
        self.serve(install_script(VERSION, signature=False))
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn("FAIL  the install did not check the release's signature", out)

    def test_another_latest_release_fails(self):
        self.serve(install_script('0.1.1'))
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn(f'did not install Fluidcraft {VERSION}', out)

    def test_an_app_that_says_another_version_fails(self):
        self.serve(install_script(VERSION, app_version='0.0.9'))
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn('the installed app says `fluidcraft 0.0.9`', out)

    def test_a_system_without_fuse_fails(self):
        self.serve(install_script(VERSION, fuse=False))
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn('no setuid FUSE helper', out)

    def test_a_readme_naming_another_version_fails_before_installing(self):
        self.readme.write_text(README.replace(f'v{VERSION}', 'v0.0.9'))
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn("the README's command installs from v0.0.9, not v0.1.0", out)
        self.assertFalse((self.dir / 'wget-args').exists(), 'nothing was run')

    def test_a_readme_with_two_commands_fails(self):
        self.readme.write_text(README + f'\nwget -qO- {URL} | sh\n')
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn('the README has 2 install commands', out)

    def test_a_home_that_holds_an_install_is_refused(self):
        (self.home / 'Applications').mkdir()
        (self.home / 'Applications' / 'Fluidcraft.AppImage').write_text('old')
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn('already holds an install', out)

    def test_the_real_readme_has_one_command(self):
        """The README in this commit has exactly one install command, for the version in
        Cargo.toml (test_install_script checks that they agree)."""
        readme = (download_check.ROOT / 'README.md').read_text()
        found = [m for m in map(download_check.COMMAND.match, readme.splitlines()) if m]
        self.assertEqual(len(found), 1)
        download_check.readme_command(readme, found[0]['version'])


class Versions(unittest.TestCase):
    def run_main(self, *args):
        out = io.StringIO()
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(out), \
                contextlib.redirect_stderr(out):
            output = Path(tmp) / 'out'
            code = download_check.main([*args, '--github-output', str(output)]
                                       if args[0] == 'version' else list(args))
            written = output.read_text() if output.exists() else ''
        return code, out.getvalue(), written

    def test_a_release_tag_gives_its_version(self):
        code, _, written = self.run_main('version', '--tag', 'v1.2.3')
        self.assertEqual((code, written), (0, 'version=1.2.3\n'))
        code, _, written = self.run_main('version', '--version', '0.1.0')
        self.assertEqual((code, written), (0, 'version=0.1.0\n'))

    def test_a_pre_release_or_a_name_is_refused(self):
        for args in (('--tag', 'v0.2.0-rc.1'), ('--tag', '0.2.0'), ('--version', 'main'),
                     ('--version', '01.2.3')):
            code, out, written = self.run_main('version', *args)
            self.assertEqual(code, 1, args)
            self.assertEqual(written, '', args)

    def srcinfo(self, text):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp)
        path = tmp / '.SRCINFO'
        if text is not None:
            path.write_text(text)
        return path

    def test_the_aur_recipe_must_be_the_released_version(self):
        text = ('pkgbase = fluidcraft-bin\n\tpkgdesc = CFD\n\tpkgver = 0.1.0\n\tpkgrel = 1\n'
                '\tsource = fluidcraft-0.1.0-x86_64.tar.gz::https://example/a = b\n\n'
                'pkgname = fluidcraft-bin\n')
        code, out, _ = self.run_main('aur', '--srcinfo', str(self.srcinfo(text)),
                                     '--version', '0.1.0')
        self.assertEqual(code, 0, out)
        self.assertIn("the AUR's fluidcraft-bin is 0.1.0-1", out)
        code, out, _ = self.run_main('aur', '--srcinfo', str(self.srcinfo(text)),
                                     '--version', '0.1.1')
        self.assertEqual(code, 1)
        self.assertIn("the AUR's fluidcraft-bin is 0.1.0-1, not 0.1.1", out)

    def test_an_empty_aur_clone_says_the_package_is_not_there(self):
        code, out, _ = self.run_main('aur', '--srcinfo', str(self.srcinfo(None)),
                                     '--version', '0.1.0')
        self.assertEqual(code, 1)
        self.assertIn('the AUR has no fluidcraft-bin recipe', out)


if __name__ == '__main__':
    unittest.main()
