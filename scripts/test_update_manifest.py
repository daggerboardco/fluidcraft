"""The update manifest script writes latest.json from the CHANGELOG and signs it
with ML-DSA-87 through OpenSSL, with a throwaway key."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import shutil
import tempfile
import unittest

import update_manifest as um
import update_manifest

CHANGELOG = """# Changelog

## [Unreleased]

### Added

- Not released yet.

## [0.2.0] - 2027-01-15

### Added

- Help → Check for updates…

### Fixed

- A fix.

## [0.1.0] - 2026-12-20

- First release.
"""

HAS_ML_DSA = um.supports_ml_dsa()
NO_ML_DSA = 'this OpenSSL cannot sign with ML-DSA-87 (needs OpenSSL 3.5 or newer)'


def scratch(test):
    path = Path(tempfile.mkdtemp())
    test.addCleanup(shutil.rmtree, path, ignore_errors=True)
    return path


def run(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = um.main([str(a) for a in argv])
    return code, out.getvalue(), err.getvalue()


class Write(unittest.TestCase):
    def setUp(self):
        self.dir = scratch(self)
        self.changelog = self.dir / 'CHANGELOG.md'
        self.changelog.write_text(CHANGELOG)
        self.appimage = self.dir / 'Fluidcraft-0.2.0-x86_64.AppImage'
        self.appimage.write_bytes(b'appimage bytes')
        self.archive = self.dir / 'fluidcraft-0.2.0-x86_64.tar.gz'
        self.archive.write_bytes(b'archive')
        self.out = self.dir / 'latest.json'

    def write(self, *extra, version='0.2.0'):
        return run('write', '--version', version, '--date', '2027-01-15', '--changelog',
                   self.changelog, '--out', self.out, *extra, self.appimage, self.archive)

    def test_the_manifest_holds_the_version_date_notes_and_each_download(self):
        code, _, err = self.write()
        self.assertEqual(code, 0, err)
        data = json.loads(self.out.read_text())
        self.assertEqual(data['format'], 1)
        self.assertEqual(data['version'], '0.2.0')
        self.assertEqual(data['date'], '2027-01-15')
        self.assertEqual(data['notes'], '### Added\n\n- Help → Check for updates…\n\n'
                                        '### Fixed\n\n- A fix.')
        self.assertEqual(data['downloads'][0], {
            'name': 'Fluidcraft-0.2.0-x86_64.AppImage',
            'url': 'https://github.com/daggerboardco/fluidcraft/releases/download/v0.2.0/'
                   'Fluidcraft-0.2.0-x86_64.AppImage',
            'sha256': hashlib.sha256(b'appimage bytes').hexdigest(),
            'size': len(b'appimage bytes'),
        })
        self.assertEqual(data['downloads'][1]['name'], 'fluidcraft-0.2.0-x86_64.tar.gz')

    def test_a_download_folder_can_be_named(self):
        code, _, _ = self.write('--base-url', 'http://127.0.0.1:8000/files/')
        self.assertEqual(code, 0)
        url = json.loads(self.out.read_text())['downloads'][0]['url']
        self.assertEqual(url, 'http://127.0.0.1:8000/files/Fluidcraft-0.2.0-x86_64.AppImage')

    def test_a_version_without_a_changelog_section_is_refused(self):
        code, _, err = self.write(version='0.3.0')
        self.assertEqual(code, 1)
        self.assertIn('no section `## [0.3.0]`', err)
        self.assertFalse(self.out.exists())

    def test_a_version_that_is_not_a_version_number_is_refused(self):
        code, _, err = self.write(version='v0.2.0')
        self.assertEqual(code, 1)
        self.assertIn('not a version number', err)

    def test_the_unreleased_section_is_never_taken_for_a_version(self):
        with self.assertRaises(um.ManifestError):
            um.changelog_section(CHANGELOG, 'Unreleased ')
        self.assertEqual(um.changelog_section(CHANGELOG, '0.1.0'), '- First release.')


@unittest.skipUnless(HAS_ML_DSA, NO_ML_DSA)
class Sign(unittest.TestCase):
    def setUp(self):
        self.dir = scratch(self)
        self.key, self.public = um.throwaway_key(self.dir / 'keys')
        self.manifest = self.dir / 'latest.json'
        self.manifest.write_text('{"format": 1, "version": "0.2.0"}\n')

    def test_a_signed_manifest_verifies_against_the_public_key(self):
        code, out, err = run('sign', '--key', self.key, self.manifest)
        self.assertEqual(code, 0, err)
        signature = self.dir / 'latest.json.sig'
        self.assertIn('signed', out)
        self.assertEqual(len(signature.read_bytes()), 4627, 'an ML-DSA-87 signature')
        self.assertEqual(run('verify', '--public-key', self.public, self.manifest)[0], 0)
        self.assertFalse((self.dir / 'latest.json.public.pem').exists())

    def test_a_changed_manifest_or_another_key_fails_verification(self):
        run('sign', '--key', self.key, self.manifest)
        _, other = um.throwaway_key(self.dir / 'other')
        code, _, err = run('verify', '--public-key', other, self.manifest)
        self.assertEqual(code, 1)
        self.assertIn('does not match', err)
        self.manifest.write_text('{"format": 1, "version": "9.9.9"}\n')
        self.assertEqual(run('verify', '--public-key', self.public, self.manifest)[0], 1)

    def test_a_key_that_cannot_sign_leaves_no_signature(self):
        bad = self.dir / 'bad.pem'
        bad.write_text('not a key')
        code, _, err = run('sign', '--key', bad, self.manifest)
        self.assertEqual(code, 1)
        self.assertIn('nothing was signed', err)
        self.assertFalse((self.dir / 'latest.json.sig').exists())


class NoMlDsa(unittest.TestCase):
    def test_an_openssl_without_ml_dsa_is_refused_before_signing(self):
        tmp = scratch(self)
        manifest = tmp / 'latest.json'
        manifest.write_text('{}')
        code, _, err = run('--openssl', tmp / 'no-such-openssl', 'sign', '--key', tmp / 'k.pem',
                           manifest)
        self.assertEqual(code, 1)
        self.assertIn('OpenSSL 3.5 or newer', err)
        self.assertFalse((tmp / 'latest.json.sig').exists())

class SharedPieces(unittest.TestCase):
    """The release scripts' one place for the repository, download addresses,
    checksums and release versions (aur_package, release_draft, release_workflow,
    download_check and install_script use these)."""

    def test_release_url_is_the_versions_download_folder_and_file(self):
        base = f'https://github.com/{update_manifest.REPO}/releases/download/v0.1.0'
        self.assertEqual(update_manifest.release_url('0.1.0'), base)
        self.assertEqual(update_manifest.release_url('0.1.0', 'install.sh'), base + '/install.sh')

    def test_digest_is_the_sha256_and_size(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'f'
            path.write_bytes(b'abc')
            self.assertEqual(update_manifest.digest(path),
                             (hashlib.sha256(b'abc').hexdigest(), 3))

    def test_a_release_version_has_no_pre_release_part(self):
        self.assertEqual(update_manifest.release_version('1.2.3'), '1.2.3')
        for version in ('1.2.3-rc.1', 'v1.2.3', '1.2', 'main'):
            with self.subTest(version), self.assertRaises(update_manifest.ManifestError):
                update_manifest.release_version(version)

    def test_the_scripts_use_the_shared_pieces(self):
        import aur_package
        import download_check
        import install_script
        import release_draft
        self.assertFalse(hasattr(aur_package, 'REPO') or hasattr(aur_package, 'release_url')
                         or hasattr(aur_package, 'sha256'))
        self.assertFalse(hasattr(release_draft, 'download_base'))
        self.assertIs(release_draft.REPO, update_manifest.REPO)
        self.assertIn(update_manifest.REPO, install_script.RELEASES)
        with self.assertRaisesRegex(download_check.Failed, 'pre-release'):
            download_check.release_version('v1.2.3-rc.1')


if __name__ == '__main__':
    unittest.main()
