"""The signing script against a fake draft folder with throwaway keys (stand-in gh and
fluidcraft; nothing reaches GitHub). It must stop at the first problem and then sign
and upload nothing."""
import io
import unittest

import release_draft as rd
import release_fixture as fx
import sign_release
import update_manifest


@unittest.skipUnless(fx.has_ml_dsa(), 'needs OpenSSL 3.5 or newer (ML-DSA-87)')
class Signing(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.keys = fx.Keys()

    @classmethod
    def tearDownClass(cls):
        cls.keys.remove()

    def setUp(self):
        self.release = fx.FakeRelease(self.keys, signed=False, packs=False)
        self.addCleanup(self.release.remove)
        self.built, self.binary = fx.built_example(self.release.dir / 'examples')

    def sign(self, key=None, built=None, binary=None):
        out = io.StringIO()
        signed = sign_release.sign(rd.GitHub(str(self.release.gh)), fx.VERSION,
                                   key or self.keys.key,
                                   [self.built] if built is None else built,
                                   binary or self.binary, out=out)
        return signed, out.getvalue()

    def uploads(self):
        return [c for c in self.release.calls() if c.startswith('release upload')]

    def assertStoppedWithoutChanges(self, signed, out, reason):
        self.assertFalse(signed, out)
        self.assertIn('STOP', out)
        self.assertIn(reason, out)
        self.assertIn('Nothing was signed or uploaded.', out)
        self.assertEqual(self.uploads(), [])
        self.assertFalse((self.release.assets / rd.SIGNATURE).exists())

    def test_a_good_draft_is_signed_and_the_packs_and_signature_are_uploaded(self):
        signed, out = self.sign()
        self.assertTrue(signed, out)
        uploads = self.uploads()
        self.assertEqual(len(uploads), 2, uploads)
        self.assertIn(fx.PACK_NAME, uploads[0])
        self.assertIn(rd.SIGNATURE, uploads[1])
        self.assertFalse(any('--clobber' in c for c in uploads))
        self.assertTrue(update_manifest.verify(self.release.assets / rd.MANIFEST,
                                               self.release.assets / rd.SIGNATURE,
                                               self.keys.public))
        self.assertIn('Next: run the pre-publish check', out)

    def test_the_signed_draft_then_passes_the_pre_publish_check(self):
        import check_release
        self.assertTrue(self.sign()[0])
        out = io.StringIO()
        self.assertTrue(check_release.run(rd.GitHub(str(self.release.gh)), fx.VERSION,
                                          out=out), out.getvalue())


    def test_a_wrong_file_stops_before_signing(self):
        (self.release.assets / f'fluidcraft-{fx.VERSION}-x86_64.tar.gz').write_bytes(b'other')
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, f'fluidcraft-{fx.VERSION}-x86_64.tar.gz '
                                         'does not match latest.json')

    def test_a_file_listed_in_the_manifest_but_not_attached_stops(self):
        (self.release.assets / f'Fluidcraft-{fx.VERSION}-x86_64.AppImage').unlink()
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'not attached to the draft')

    def test_a_file_the_manifest_does_not_list_stops(self):
        (self.release.assets / 'extra.bin').write_bytes(b'x')
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'latest.json does not list: extra.bin')

    def test_a_manifest_of_another_version_stops(self):
        self.release.write_manifest(version='0.2.0')
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'latest.json says version 0.2.0, but '
                                         'the draft is v0.1.0')

    def test_a_release_commit_of_another_version_stops(self):
        self.release.write_commit(version='0.1.1')
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'Cargo.toml says version 0.1.1')

    def test_wrong_notes_stop(self):
        self.release.write_manifest(notes='### Added\n\n- Something else.')
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'the notes in latest.json differ from '
                                         'the CHANGELOG section [0.1.0]')

    def test_it_stops_at_the_first_problem(self):
        (self.release.assets / f'fluidcraft-{fx.VERSION}-x86_64.tar.gz').write_bytes(b'other')
        self.release.write_commit(version='0.1.1')
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'does not match latest.json')
        self.assertEqual(out.count('STOP'), 1)
        self.assertNotIn('Cargo.toml', out)

    def test_a_pack_that_differs_from_its_pin_stops(self):
        built, binary = fx.built_example(self.release.dir / 'other', data=b'kcap')
        signed, out = self.sign(built=[built], binary=binary)
        self.assertStoppedWithoutChanges(signed, out, 'does not match its pin')

    def test_every_pinned_pack_must_be_given(self):
        signed, out = self.sign(built=[])
        self.assertStoppedWithoutChanges(signed, out, 'the catalogue pins tiny; given none')

    def test_an_attached_pack_is_checked_and_not_uploaded_again(self):
        (self.release.assets / fx.PACK_NAME).write_bytes(fx.PACK)
        signed, out = self.sign()
        self.assertTrue(signed, out)
        self.assertIn('already attached and matches its pin', out)
        uploads = self.uploads()
        self.assertEqual(len(uploads), 1, uploads)
        self.assertIn(rd.SIGNATURE, uploads[0])

    def test_an_attached_pack_that_differs_from_its_pin_stops(self):
        (self.release.assets / fx.PACK_NAME).write_bytes(b'kcap')
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'the catalogue pins 4 bytes')

    def test_a_signature_by_another_key_is_deleted_and_not_uploaded(self):
        signed, out = self.sign(key=self.keys.other_key)
        self.assertStoppedWithoutChanges(signed, out, 'does not check out against '
                                         'data/update-key.pem of the release commit')
        self.assertNotIn('uploaded', out.replace('Nothing was signed or uploaded.', ''))

    def test_a_release_commit_without_a_public_key_stops(self):
        (self.release.commit / rd.PUBLIC_KEY).write_text(fx.KEY_FILE_TEXT)
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'holds no public key')

    def test_a_draft_that_is_already_signed_stops(self):
        self.release.sign()
        signed, out = self.sign()
        self.assertFalse(signed)
        self.assertIn('already has latest.json.sig', out)
        self.assertEqual(self.uploads(), [])

    def test_without_a_draft_nothing_happens(self):
        (self.release.state / 'release.json').unlink()
        signed, out = self.sign()
        self.assertStoppedWithoutChanges(signed, out, 'there is no draft release v0.1.0')

    def test_an_openssl_without_ml_dsa_stops_before_anything(self):
        openssl = fx.executable(self.release.dir / 'openssl', 'import sys\nsys.exit(0)\n')
        out = io.StringIO()
        signed = sign_release.sign(rd.GitHub(str(self.release.gh)), fx.VERSION, self.keys.key,
                                   [self.built], self.binary, openssl_bin=str(openssl), out=out)
        self.assertStoppedWithoutChanges(signed, out.getvalue(), 'cannot sign with ML-DSA-87')
        self.assertEqual(self.release.calls(), [])


if __name__ == '__main__':
    unittest.main()
