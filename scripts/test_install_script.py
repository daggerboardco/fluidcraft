"""The install script (packaging/linux/install.sh, written by install_script.py)
installs for one user from a set of release files, and refuses what doesn't check out.

Each test serves release files from a loopback web server, runs the script as
`… | sh` reads it (from standard input) with a fresh home folder, and looks at what
the user would find: the AppImage, the menu entry, the icon and the messages.
"""
import functools
import hashlib
import http.server
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile
import threading
import unittest

import install_script
import install_test
import linux_archive
import update_manifest

ROOT = Path(__file__).resolve().parent.parent
NAME = 'Fluidcraft.AppImage'
ML_DSA = update_manifest.supports_ml_dsa()
FUSE_HELPERS = ('fusermount', 'fusermount3')
# Stand-in for Ubuntu 24.04's OpenSSL, which has no ML-DSA.
OLD_OPENSSL = '''case "$1" in
version) echo 'OpenSSL 3.0.13 30 Jan 2024 (Library: OpenSSL 3.0.13 30 Jan 2024)' ;;
list) echo '  RSA @ default' ;;
*) exit 1 ;;
esac
'''


class Quiet(http.server.SimpleHTTPRequestHandler):
    """Serves the release folder. /hop/N/<path> redirects N times before
    serving <path> (/hop-relative/N/… with a Location without the host);
    /to-https/<path> redirects to the same server's https address."""

    def log_message(self, *args):
        pass

    def do_GET(self):
        parts = self.path.split('/', 3)
        if len(parts) == 4 and parts[1] in ('hop', 'hop-relative') and parts[2].isdigit():
            hops = int(parts[2])
            rest = (f'/{parts[1]}/{hops - 1}/' if hops > 1 else '/') + parts[3]
            origin = '' if parts[1] == 'hop-relative' else f'http://{self.headers["Host"]}'
            return self.redirect(origin + rest)
        if self.path.startswith('/to-https/'):
            return self.redirect(f'https://{self.headers["Host"]}/{self.path[10:]}')
        return super().do_GET()

    def redirect(self, location):
        self.send_response(302)
        self.send_header('Location', location)
        self.send_header('Content-Length', '0')
        self.end_headers()


class Release:
    """A folder of release files on a loopback web server."""

    def __init__(self, root):
        self.dir = Path(root)
        self.dir.mkdir(parents=True, exist_ok=True)
        handler = functools.partial(Quiet, directory=str(self.dir))
        self.server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.url = f'http://127.0.0.1:{self.server.server_address[1]}'
        self.key = None  # the private key latest.json is signed with

    def close(self):
        self.server.shutdown()
        self.server.server_close()

    def publish(self, image, version='0.1.0', served=None, key=None):
        """Lists `image` in latest.json; serves `served` (default `image`) as the
        download. Signs latest.json with `key` (default: the test's key) when
        OpenSSL can; key=False leaves it unsigned."""
        if key is None:
            key = self.key
        listed = self.dir / f'Fluidcraft-{version}-x86_64.AppImage'
        listed.write_bytes(image)
        manifest = update_manifest.manifest(version, '2027-01-15', 'Notes.', [listed], self.url)
        if served is not None:
            listed.write_bytes(served)
        path = self.dir / 'latest.json'
        path.write_text(update_manifest.json.dumps(manifest, indent=2) + '\n')
        (self.dir / 'latest.json.sig').unlink(missing_ok=True)
        if key:
            self.sign(key)
        return manifest

    def serve_from(self, manifest, url):
        """Changes latest.json's AppImage address to `url` + its name, and
        signs it again."""
        download = manifest['downloads'][0]
        download['url'] = url + download['name']
        (self.dir / 'latest.json').write_text(update_manifest.json.dumps(manifest, indent=2) + '\n')
        self.sign()

    def sign(self, key=None):
        """Signs latest.json as it is now (when OpenSSL can)."""
        if ML_DSA:
            (self.dir / 'latest.json.sig').unlink(missing_ok=True)
            update_manifest.sign(self.dir / 'latest.json', key or self.key)


def tool_folder(folder, leave_out=(), extra=None):
    """A folder of links to every program on PATH except `leave_out`, plus
    `extra` stand-in programs ({name: shell script body})."""
    folder.mkdir(parents=True)
    for directory in os.environ.get('PATH', '/usr/bin:/bin').split(':'):
        if not os.path.isdir(directory):
            continue
        for name in os.listdir(directory):
            target = Path(directory) / name
            link = folder / name
            if name in leave_out or link.exists() or link.is_symlink():
                continue
            if target.is_file() and os.access(target, os.X_OK):
                link.symlink_to(target)
    for name, body in (extra or {}).items():
        stand_in = folder / name
        stand_in.unlink(missing_ok=True)
        stand_in.write_text('#!/bin/sh\n' + body)
        stand_in.chmod(0o755)
    return str(folder)


def setuid_helper_on_path():
    for directory in os.environ.get('PATH', '').split(':'):
        for name in FUSE_HELPERS:
            path = Path(directory) / name
            if path.is_file():
                info = path.stat()
                if info.st_uid == 0 and info.st_mode & stat.S_ISUID:
                    return True
    return False


class InstallScript(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.release = Release(self.tmp / 'release')
        self.addCleanup(self.release.close)
        self.home = self.tmp / 'home'
        self.home.mkdir()
        # A test script: the throwaway key and this server put in when it is
        # written, as install_script.py --test-key does.
        self.keys = self.throwaway_keys()
        self.release.key = self.keys / 'key.pem'
        self.script = self.write_script((self.keys / 'public.pem').read_text())
        self.image = b'\x7fELF a stand-in AppImage ' + os.urandom(64)

    def throwaway_keys(self, name='keys'):
        update_manifest.throwaway_key(self.tmp / name) if ML_DSA else self.copy_fixture_key(name)
        return self.tmp / name

    def copy_fixture_key(self, name):
        # Without ML-DSA here, a committed public key stands in (nothing is signed).
        (self.tmp / name).mkdir()
        shutil.copy(ROOT / 'tests' / 'fixtures' / 'update' / 'public.pem', self.tmp / name)
        (self.tmp / name / 'key.pem').write_text('')

    def write_script(self, key_text, releases=None):
        script = self.tmp / 'install.sh'
        script.write_text(install_script.render(install_script.TEMPLATE.read_text(),
                                                key_text, install_script.ICON.read_text(),
                                                releases or self.release.url))
        return script

    def install(self, path=None, **env):
        environment = {'HOME': str(self.home), 'LANG': 'C.UTF-8',
                       'PATH': path or os.environ.get('PATH', '/usr/bin:/bin')}
        environment.update(env)
        run = subprocess.run(['sh'], input=self.script.read_bytes(), env=environment,
                             capture_output=True, timeout=120)
        run.stdout, run.stderr = run.stdout.decode(), run.stderr.decode()
        return run

    def applications(self):
        folder = self.home / 'Applications'
        return sorted(p.name for p in folder.iterdir()) if folder.exists() else []

    def installed(self):
        return self.home / 'Applications' / NAME

    def menu_entry(self):
        return self.home / '.local' / 'share' / 'applications' / 'fluidcraft.desktop'

    def entry_values(self):
        values = {}
        for line in self.menu_entry().read_text().splitlines():
            key, sep, value = line.partition('=')
            if sep:
                values[key] = value
        return values

    def assert_ok(self, run):
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)

    def assert_refused(self, run, words):
        self.assertNotEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn(words, run.stderr)
        self.assertIn('Nothing was installed', run.stderr)

    # Installing

    def test_installs_the_appimage_as_an_executable_in_the_applications_folder(self):
        self.release.publish(self.image)
        run = self.install()
        self.assert_ok(run)
        self.assertEqual(self.installed().read_bytes(), self.image)
        self.assertTrue(os.access(self.installed(), os.X_OK))
        self.assertIn('Fluidcraft 0.1.0 is installed', run.stdout)
        self.assertEqual(sorted(p.name for p in self.installed().parent.iterdir()), [NAME])

    def test_the_menu_entry_starts_the_appimage_by_its_absolute_path_with_its_icon(self):
        self.release.publish(self.image)
        self.assert_ok(self.install())
        values = self.entry_values()
        self.assertEqual(values['Exec'], f'"{self.installed()}"')
        self.assertEqual(values['Name'], 'Fluidcraft')
        icon = Path(values['Icon'])
        self.assertTrue(icon.is_absolute())
        self.assertEqual(icon, self.home / '.local/share/icons/hicolor/scalable/apps/fluidcraft.svg')
        self.assertEqual(icon.read_text().strip(), install_script.ICON.read_text().strip())
        if shutil.which('desktop-file-validate'):
            checked = subprocess.run(['desktop-file-validate', str(self.menu_entry())],
                                     capture_output=True, text=True)
            self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)

    def test_a_home_folder_with_spaces_and_signs_still_gives_a_working_menu_entry(self):
        self.home = self.tmp / 'my home $HOME "x" `y` \\z'
        self.home.mkdir()
        self.release.publish(self.image)
        self.assert_ok(self.install())
        self.assertEqual(install_test.exec_path(self.menu_entry()), self.installed())
        if shutil.which('desktop-file-validate'):
            checked = subprocess.run(['desktop-file-validate', str(self.menu_entry())],
                                     capture_output=True, text=True)
            self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)

    def test_running_it_again_installs_the_newest_release_in_the_same_place(self):
        self.release.publish(self.image)
        self.assert_ok(self.install())
        newer = b'\x7fELF the next release ' + os.urandom(64)
        self.release.publish(newer, version='0.1.1')
        run = self.install()
        self.assert_ok(run)
        self.assertIn('Fluidcraft 0.1.1 is installed', run.stdout)
        self.assertEqual(self.installed().read_bytes(), newer)
        self.assertEqual(sorted(p.name for p in self.installed().parent.iterdir()), [NAME])
        self.assertEqual(self.entry_values()['Exec'], f'"{self.installed()}"')

    # Refusing

    def test_a_download_that_doesnt_match_its_sha256_is_deleted_and_nothing_is_installed(self):
        self.release.publish(self.image, served=self.image[:-1] + bytes([self.image[-1] ^ 1]))
        run = self.install()
        self.assert_refused(run, "didn't match the SHA-256")
        self.assertEqual(self.applications(), [])
        self.assertFalse(self.menu_entry().exists())

    def test_a_download_that_doesnt_match_leaves_the_installed_copy_as_it_was(self):
        self.release.publish(self.image)
        self.assert_ok(self.install())
        self.release.publish(b'newer', version='0.1.1', served=b'newe!')
        self.assert_refused(self.install(), "didn't match the SHA-256")
        self.assertEqual(self.installed().read_bytes(), self.image)
        self.assertEqual(sorted(p.name for p in self.installed().parent.iterdir()), [NAME])

    def test_a_download_larger_than_listed_is_stopped_and_nothing_is_installed(self):
        self.release.publish(b'listed', served=b'listed, and more after it')
        self.assert_refused(self.install(), 'larger than the size the release lists')
        self.assertEqual(self.applications(), [])

    def test_a_download_address_that_isnt_https_is_refused_before_downloading(self):
        manifest = self.release.publish(self.image)
        manifest['downloads'][0]['url'] = 'http://example.com/' + manifest['downloads'][0]['name']
        (self.release.dir / 'latest.json').write_text(update_manifest.json.dumps(manifest))
        self.release.sign()
        self.assert_refused(self.install(), 'is not https')
        self.assertFalse(self.installed().exists())

    def test_a_release_folder_that_isnt_https_is_refused_when_the_script_is_written(self):
        with self.assertRaisesRegex(install_script.ScriptError, 'https'):
            self.write_script((self.keys / 'public.pem').read_text(),
                              'http://example.com/releases')

    def test_the_script_reads_no_variables_that_change_where_or_what_it_trusts(self):
        # Earlier test builds read the release folder and a test key from the
        # environment; a shipped script must not.
        self.release.publish(self.image)
        other = Release(self.tmp / 'other')
        self.addCleanup(other.close)
        other.key = self.release.key
        other.publish(b'\x7fELF someone else ' + os.urandom(64))
        run = self.install(FLUIDCRAFT_RELEASE_URL=other.url,
                           FLUIDCRAFT_TEST_PUBLIC_KEY=str(self.tmp / 'nothing.pem'))
        self.assert_ok(run)
        self.assertEqual(self.installed().read_bytes(), self.image)
        self.assertNotRegex(install_script.TEMPLATE.read_text(), r'\$\{?FLUIDCRAFT_')

    def test_a_link_where_the_appimage_goes_is_left_alone(self):
        self.release.publish(self.image)
        (self.home / 'Applications').mkdir()
        elsewhere = self.tmp / 'elsewhere'
        elsewhere.write_bytes(b'mine')
        self.installed().symlink_to(elsewhere)
        self.assert_refused(self.install(), 'is a link or not a file')
        self.assertTrue(self.installed().is_symlink())
        self.assertEqual(elsewhere.read_bytes(), b'mine')

    # The signature

    def test_a_script_without_a_key_installs_nothing(self):
        # install_script.py never writes one; a script with an empty key
        # block, however made, must not install unchecked.
        self.script.write_text(self.script.read_text().replace(
            (self.keys / 'public.pem').read_text().strip(), ''))
        self.release.publish(self.image)
        self.assert_refused(self.install(), 'holds no release key')
        self.assertEqual(self.applications(), [])

    def test_an_openssl_older_than_3_5_installs_and_says_plainly_what_was_checked(self):
        self.release.publish(self.image)
        path = tool_folder(self.tmp / 'bin', extra={'openssl': OLD_OPENSSL})
        run = self.install(path=path)
        self.assert_ok(run)
        self.assertIn("The release's signature wasn't checked: that needs OpenSSL 3.5 or "
                      'newer, and this system has OpenSSL 3.0.13.', run.stdout)
        self.assertIn("The download was checked against the SHA-256 checksum in the "
                      "release's file list, which came over HTTPS.", run.stdout)
        self.assertNotIn('Checked the release', run.stdout)

    @unittest.skipUnless(ML_DSA, 'needs OpenSSL 3.5 or newer (ML-DSA-87)')
    def test_a_signed_release_installs_and_says_its_signature_was_checked(self):
        self.release.publish(self.image)
        run = self.install()
        self.assert_ok(run)
        self.assertIn("Checked the release's signature.", run.stdout)
        self.assertNotIn("wasn't checked", run.stdout)
        self.assertEqual(self.installed().read_bytes(), self.image)

    @unittest.skipUnless(ML_DSA, 'needs OpenSSL 3.5 or newer (ML-DSA-87)')
    def test_a_file_list_changed_after_signing_is_refused(self):
        # The dangerous change: a different AppImage, with the list changed to match it.
        self.release.publish(self.image)
        other = b'\x7fELF someone else ' + os.urandom(64)
        listed = self.release.dir / 'latest.json'
        manifest = update_manifest.json.loads(listed.read_text())
        manifest['downloads'][0]['sha256'] = hashlib.sha256(other).hexdigest()
        manifest['downloads'][0]['size'] = len(other)
        listed.write_text(update_manifest.json.dumps(manifest, indent=2) + '\n')
        (self.release.dir / manifest['downloads'][0]['name']).write_bytes(other)
        self.assert_refused(self.install(), "doesn't match its signature")
        self.assertEqual(self.applications(), [])
        self.assertFalse(self.menu_entry().exists())

    @unittest.skipUnless(ML_DSA, 'needs OpenSSL 3.5 or newer (ML-DSA-87)')
    def test_a_release_signed_with_another_key_is_refused(self):
        other = self.throwaway_keys('other')
        self.release.publish(self.image, key=other / 'key.pem')
        self.assert_refused(self.install(), "doesn't match its signature")
        self.assertFalse(self.installed().exists())

    @unittest.skipUnless(ML_DSA, 'needs OpenSSL 3.5 or newer (ML-DSA-87)')
    def test_a_missing_signature_is_refused_when_it_can_be_checked(self):
        self.release.publish(self.image, key=False)
        self.assert_refused(self.install(), "Couldn't download the release's signature")
        self.assertFalse(self.installed().exists())

    # The FUSE helper and the downloader

    def test_without_a_setuid_fuse_helper_it_installs_and_explains_the_fix(self):
        self.release.publish(self.image)
        path = tool_folder(self.tmp / 'bin', leave_out=FUSE_HELPERS,
                           extra={'fusermount3': 'exit 0\n'})  # not setuid root
        run = self.install(path=path)
        self.assert_ok(run)
        self.assertTrue(self.installed().exists())
        self.assertIn('needs FUSE', run.stdout)
        self.assertIn('sudo apt install fuse3', run.stdout)
        self.assertIn(f'"{self.installed()}" --appimage-extract-and-run', run.stdout)

    @unittest.skipUnless(setuid_helper_on_path(), 'this system has no setuid fusermount')
    def test_with_a_setuid_fuse_helper_it_says_nothing_about_fuse(self):
        self.release.publish(self.image)
        run = self.install()
        self.assert_ok(run)
        self.assertNotIn('FUSE', run.stdout + run.stderr)

    def test_without_wget_or_curl_it_says_what_to_add(self):
        self.release.publish(self.image)
        path = tool_folder(self.tmp / 'bin', leave_out=('curl', 'wget'))
        self.assert_refused(self.install(path=path), 'sudo apt install wget')
        self.assertEqual(self.applications(), [])

    # Redirects, with either downloader

    def downloaders(self):
        """PATH folders that make the script download with curl, then wget."""
        found = []
        if shutil.which('curl'):
            found.append(('curl', None))
        if shutil.which('wget'):
            found.append(('wget', tool_folder(self.tmp / 'wget-only', leave_out=('curl',))))
        return found

    def test_a_download_redirected_up_to_five_times_installs(self):
        for name, path in self.downloaders():
            with self.subTest(name):
                manifest = self.release.publish(self.image)
                self.release.serve_from(manifest, f'{self.release.url}/hop/5/')
                self.assert_ok(self.install(path=path))
                self.assertEqual(self.installed().read_bytes(), self.image)
                self.installed().unlink()

    def test_a_download_redirected_more_than_five_times_is_stopped(self):
        for name, path in self.downloaders():
            with self.subTest(name):
                manifest = self.release.publish(self.image)
                self.release.serve_from(manifest, f'{self.release.url}/hop/6/')
                self.assert_refused(self.install(path=path), "Couldn't download")
                self.assertEqual(self.applications(), [])

    def test_a_redirect_to_another_kind_of_address_is_stopped(self):
        # The script follows a redirect only to the kind of address it
        # started with. Here that is an http address on this computer, which
        # a test script may use, sent on to https; a release starts at https,
        # and the same check stops a redirect to http (the stand-in test below).
        for name, path in self.downloaders():
            with self.subTest(name):
                manifest = self.release.publish(self.image)
                self.release.serve_from(manifest, f'{self.release.url}/to-https/')
                self.assert_refused(self.install(path=path), "Couldn't download")
                self.assertEqual(self.applications(), [])

    # wget (Ubuntu's desktop has no curl)

    def wget_only(self, extra=None):
        return tool_folder(self.tmp / 'bin', leave_out=('curl',), extra=extra)

    @unittest.skipUnless(shutil.which('wget'), 'needs wget')
    def test_it_downloads_with_wget_when_there_is_no_curl(self):
        self.release.publish(self.image)
        run = self.install(path=self.wget_only())
        self.assert_ok(run)
        self.assertEqual(self.installed().read_bytes(), self.image)

    @unittest.skipUnless(shutil.which('wget'), 'needs wget')
    def test_with_wget_a_download_that_doesnt_match_is_refused(self):
        self.release.publish(self.image, served=self.image[:-1] + bytes([self.image[-1] ^ 1]))
        self.assert_refused(self.install(path=self.wget_only()), "didn't match the SHA-256")
        self.assertEqual(self.applications(), [])

    @unittest.skipUnless(shutil.which('wget'), 'needs wget')
    def test_with_wget_a_download_larger_than_listed_is_stopped(self):
        self.release.publish(b'listed', served=b'listed, and more after it')
        self.assert_refused(self.install(path=self.wget_only()),
                            'larger than the size the release lists')
        self.assertEqual(self.applications(), [])

    @unittest.skipUnless(shutil.which('wget'), 'needs wget')
    def test_with_wget_a_relative_redirect_is_followed_on_the_same_server(self):
        manifest = self.release.publish(self.image)
        self.release.serve_from(manifest, f'{self.release.url}/hop-relative/2/')
        self.assert_ok(self.install(path=self.wget_only()))
        self.assertEqual(self.installed().read_bytes(), self.image)

    def https_stand_in(self, redirects):
        """A wget that answers https addresses itself, from `redirects`
        ({https address: where it redirects}, or the release file it serves),
        and hands the rest to the real wget. It logs every address."""
        cases = ''.join(
            f"'{address}') printf '  HTTP/1.1 302 Found\\n  Location: %s\\n' '{target}' >&2; exit 8 ;;\n"
            if not target.startswith('file:') else
            f"'{address}') printf '  HTTP/1.1 200 OK\\n' >&2; cat '{self.release.dir / target[5:]}'; exit 0 ;;\n"
            for address, target in redirects.items())
        body = (f'for a; do address=$a; done\necho "$address" >> "{self.tmp}/wget.log"\n'
                f'case "$address" in\n{cases}https://*) exit 4 ;;\nesac\n'
                f'exec {shutil.which("wget")} "$@"\n')
        return self.wget_only(extra={'wget': body})

    def asked(self):
        return (self.tmp / 'wget.log').read_text().split()

    @unittest.skipUnless(shutil.which('wget'), 'needs wget')
    def test_with_wget_an_https_download_redirected_to_http_is_stopped(self):
        # No https server here: a stand-in wget answers the https address
        # with a redirect to the real (http) release server.
        manifest = self.release.publish(self.image)
        name = manifest['downloads'][0]['name']
        self.release.serve_from(manifest, 'https://downloads.invalid/')
        path = self.https_stand_in({f'https://downloads.invalid/{name}':
                                    f'{self.release.url}/{name}'})
        run = self.install(path=path)
        self.assert_refused(run, "sent the download on to an address that isn't https")
        self.assertNotIn(f'{self.release.url}/{name}', self.asked())
        self.assertEqual(self.applications(), [])

    @unittest.skipUnless(shutil.which('wget'), 'needs wget')
    def test_with_wget_an_https_download_redirected_on_https_is_followed(self):
        manifest = self.release.publish(self.image)
        name = manifest['downloads'][0]['name']
        self.release.serve_from(manifest, 'https://downloads.invalid/')
        path = self.https_stand_in({
            f'https://downloads.invalid/{name}': f'https://assets.invalid/x/{name}',
            f'https://assets.invalid/x/{name}': '/y/' + name,
            f'https://assets.invalid/y/{name}': 'file:' + name})
        self.assert_ok(self.install(path=path))
        self.assertEqual(self.installed().read_bytes(), self.image)
        self.assertEqual(self.asked()[-3:], [f'https://downloads.invalid/{name}',
                                             f'https://assets.invalid/x/{name}',
                                             f'https://assets.invalid/y/{name}'])

    def test_a_home_folder_with_a_percent_sign_is_refused(self):
        # GLib's menus can't start a program whose path has a % in it.
        self.home = self.tmp / '100%'
        self.home.mkdir()
        self.release.publish(self.image)
        self.assert_refused(self.install(), "line break or a %")
        self.assertEqual(self.applications(), [])

    def test_it_refuses_to_run_as_root(self):
        self.release.publish(self.image)
        path = tool_folder(self.tmp / 'bin', extra={'id': 'echo 0\n'})
        self.assert_refused(self.install(path=path), 'without sudo')
        self.assertFalse(self.installed().exists())


def built_in_key(script):
    """The text of the script's built-in key (between its here-document lines)."""
    return script.split("<<'FLUIDCRAFT_KEY'\n", 1)[1].split('\nFLUIDCRAFT_KEY\n', 1)[0].strip()


class ScriptFile(unittest.TestCase):
    """install_script.py puts the release key and the icon of the same commit in."""

    def render(self, key_text, releases=install_script.RELEASES):
        return install_script.render(install_script.TEMPLATE.read_text(), key_text,
                                     install_script.ICON.read_text(), releases)

    def test_a_release_script_is_refused_while_the_key_file_holds_no_key(self):
        # data/update-key.pem holds only explanatory text until the release key exists.
        with self.assertRaisesRegex(install_script.ScriptError, 'no public key'):
            self.render((ROOT / 'data' / 'update-key.pem').read_text())
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / 'install.sh'
            self.assertEqual(install_script.main(['--out', str(out)]), 1)
            self.assertFalse(out.exists())

    def test_a_release_script_reads_the_newest_release_on_github(self):
        key = (ROOT / 'tests' / 'fixtures' / 'update' / 'public.pem').read_text()
        script = self.render(key)
        self.assertIn('\nRELEASES=https://github.com/daggerboardco/fluidcraft/releases/'
                      'latest/download\n', script)
        self.assertIn(install_script.ICON.read_text().strip(), script)

    def test_a_test_script_holds_the_test_key_and_release_folder(self):
        key = ROOT / 'tests' / 'fixtures' / 'update' / 'public.pem'
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / 'install.sh'
            self.assertEqual(install_script.main(['--test-key', str(key), '--release-url',
                                                  'http://127.0.0.1:8000/release',
                                                  '--out', str(out)]), 0)
            script = out.read_text()
        self.assertEqual(built_in_key(script), key.read_text().strip())
        self.assertIn('\nRELEASES=http://127.0.0.1:8000/release\n', script)

    def test_only_a_test_script_reads_another_release_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / 'install.sh'
            self.assertEqual(install_script.main(['--release-url', 'https://example.com/x',
                                                  '--out', str(out)]), 2)
            self.assertFalse(out.exists())

    def test_the_key_block_is_put_in_without_the_text_around_it(self):
        key = (ROOT / 'tests' / 'fixtures' / 'update' / 'public.pem').read_text().strip()
        script = self.render('An explanation.\n\n' + key + '\n\nMore words.\n')
        self.assertEqual(built_in_key(script), key)

    def test_two_keys_or_a_broken_block_are_refused(self):
        key = (ROOT / 'tests' / 'fixtures' / 'update' / 'public.pem').read_text()
        with self.assertRaisesRegex(install_script.ScriptError, 'more than one'):
            self.render(key + key)
        with self.assertRaisesRegex(install_script.ScriptError, 'no complete public key'):
            self.render(key.split('-----END')[0])

    def test_the_written_script_is_executable(self):
        key = ROOT / 'tests' / 'fixtures' / 'update' / 'public.pem'
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / 'install.sh'
            self.assertEqual(install_script.main(['--key', str(key), '--out', str(out)]), 0)
            self.assertTrue(os.access(out, os.X_OK))
            self.assertTrue(out.read_text().startswith('#!/bin/sh\n'))

    def test_the_readme_install_command_names_this_version(self):
        # The release pull request points the install instructions at the version
        # (docs/adr/0022); a version change without it fails here.
        version = linux_archive.cargo_version()
        command = ('wget -qO- https://github.com/daggerboardco/fluidcraft/releases/download/'
                   f'v{version}/install.sh | sh')
        self.assertIn(command, (ROOT / 'README.md').read_text())


if __name__ == '__main__':
    unittest.main()
