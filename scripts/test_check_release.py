"""The pre-publish check against a fake draft folder signed with a throwaway key
(stand-in gh; nothing reaches GitHub)."""
import contextlib
import io
import os
import unittest
from unittest import mock

import check_release
import release_draft as rd
import release_fixture as fx


@unittest.skipUnless(fx.has_ml_dsa(), 'needs OpenSSL 3.5 or newer (ML-DSA-87)')
class PrePublishCheck(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.keys = fx.Keys()

    @classmethod
    def tearDownClass(cls):
        cls.keys.remove()

    def setUp(self):
        self.release = fx.FakeRelease(self.keys)
        self.addCleanup(self.release.remove)

    def check(self):
        out = io.StringIO()
        passed = check_release.run(rd.GitHub(str(self.release.gh)), fx.VERSION, out=out)
        return passed, out.getvalue()

    def assertOnlyFails(self, output, *conditions):
        failed = [line for line in output.splitlines() if line.startswith('FAIL')]
        self.assertEqual(len(failed), len(conditions), output)
        for line, condition in zip(failed, conditions):
            self.assertIn(condition, line, output)

    def test_a_complete_signed_draft_passes_and_lists_every_condition(self):
        passed, out = self.check()
        self.assertTrue(passed, out)
        for condition in check_release.CONDITIONS:
            self.assertIn(f'PASS  {condition}', out)
        self.assertIn('the draft can be published', out)
        self.assertFalse([c for c in self.release.calls() if 'upload' in c], 'it only reads')

    def test_a_wrong_file_fails_the_manifest_condition(self):
        (self.release.assets / f'Fluidcraft-{fx.VERSION}-x86_64.AppImage').write_bytes(b'other')
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'each download matches the signed latest.json')
        self.assertIn(f'Fluidcraft-{fx.VERSION}-x86_64.AppImage does not match', out)
        self.assertIn('Do not publish', out)

    def test_a_manifest_of_another_version_fails(self):
        self.release.write_manifest(version='0.2.0')
        (self.release.assets / rd.SIGNATURE).unlink()
        self.release.sign()
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'each download matches the signed latest.json')
        self.assertIn('says version 0.2.0, not 0.1.0', out)

    def test_a_missing_signature_fails(self):
        (self.release.assets / rd.SIGNATURE).unlink()
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'exactly the expected files', 'latest.json.sig checks out')
        self.assertIn('missing latest.json.sig', out)
        self.assertIn('run the signing script', out)

    def test_a_signature_by_another_key_fails(self):
        (self.release.assets / rd.SIGNATURE).unlink()
        self.release.sign(self.keys.other_key)
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'latest.json.sig checks out')
        self.assertIn('does not check out against the public key in the release commit', out)

    def test_a_release_commit_without_a_public_key_fails_the_signature(self):
        (self.release.commit / rd.PUBLIC_KEY).write_text(fx.KEY_FILE_TEXT)
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'latest.json.sig checks out')
        self.assertIn('holds no public key', out)

    def test_a_file_that_latest_json_does_not_list_fails(self):
        (self.release.assets / 'notes.txt').write_text('extra')
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'exactly the expected files')
        self.assertIn('not expected notes.txt', out)

    def test_a_pack_that_differs_from_its_pin_fails(self):
        (self.release.assets / fx.PACK_NAME).write_bytes(b'kcap')
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'the example packs match the catalogue')
        self.assertIn('the catalogue pins 4 bytes', out)

    def test_a_missing_pack_fails(self):
        (self.release.assets / fx.PACK_NAME).unlink()
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'exactly the expected files', 'the example packs match')

    def test_the_install_test_must_have_passed_on_this_exact_commit(self):
        run = self.release.settings['runs'][0]
        for change in ({'conclusion': 'failure'}, {'headSha': 'f' * 40},
                       {'workflow': 'ci.yml'}):
            with self.subTest(change):
                self.release.settings['runs'] = [dict(run, **change)]
                self.release.save_settings()
                passed, out = self.check()
                self.assertFalse(passed)
                self.assertOnlyFails(out, 'the install test passed on this exact commit')
                self.assertIn(f'no successful run of {rd.INSTALL_TEST_WORKFLOW} on {fx.COMMIT}',
                              out)

    def test_the_release_workflows_run_for_this_commit_counts_as_its_install_test(self):
        # The release workflow calls install-test.yml; its run is on main's tip, named
        # after the release commit.
        release_run = {'workflow': rd.RELEASE_WORKFLOW, 'headSha': 'a' * 40,
                       'headBranch': 'main', 'displayTitle': f'Release {fx.COMMIT}',
                       'status': 'completed', 'conclusion': 'success',
                       'event': 'workflow_dispatch', 'databaseId': 2,
                       'url': 'https://github.com/example/runs/2'}
        self.release.settings['runs'] = [release_run]
        self.release.save_settings()
        passed, out = self.check()
        self.assertTrue(passed, out)
        self.assertIn('PASS  the install test passed on this exact commit: the release '
                      f'workflow (release.yml), which runs install-test.yml, passed for '
                      f'{fx.COMMIT}: https://github.com/example/runs/2', out)
        # A run from another branch runs that branch's workflow files, which may
        # skip the tests; only a run on main, started by hand, counts.
        for change in ({'conclusion': 'failure'}, {'displayTitle': f'Release {"f" * 40}'},
                       {'workflow': 'ci.yml'}, {'headBranch': 'try-release'},
                       {'headBranch': None}, {'event': 'push'}, {'event': 'workflow_call'}):
            with self.subTest(change):
                self.release.settings['runs'] = [dict(release_run, **change)]
                self.release.save_settings()
                passed, out = self.check()
                self.assertFalse(passed)
                self.assertOnlyFails(out, 'the install test passed on this exact commit')
                self.assertIn(f'no successful run "Release {fx.COMMIT}" of the release '
                              'workflow (release.yml)', out)

    def test_immutable_releases_must_be_on(self):
        self.release.settings['immutable'] = False
        self.release.save_settings()
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'immutable releases are on')

    def test_the_settings_token_is_used_only_to_read_the_immutable_releases_setting(self):
        with mock.patch.dict(os.environ, {rd.SETTINGS_TOKEN_ENV: 'fake-settings-token'}):
            passed, out = self.check()
        self.assertTrue(passed, out)
        marked = [c for c in self.release.calls() if '[gh-auth fake-settings-token]' in c]
        self.assertEqual(len(marked), 1, self.release.calls())
        self.assertTrue(marked[0].endswith('/immutable-releases'))

    def test_an_existing_tag_fails(self):
        self.release.settings['tags'] = [rd.tag(fx.VERSION)]
        self.release.save_settings()
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertOnlyFails(out, 'the tag does not exist yet')

    def test_without_a_draft_the_draft_conditions_are_not_checked_but_still_listed(self):
        (self.release.state / 'release.json').unlink()
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertIn('there is no draft release v0.1.0', out)
        self.assertEqual(out.count('not checked: the draft could not be read'), 5, out)
        self.assertIn('PASS  immutable releases are on', out)
        self.assertIn('PASS  the tag does not exist yet', out)

    def test_a_published_release_is_not_a_draft(self):
        (self.release.state / 'release.json').write_text(
            '{"tagName": "v0.1.0", "isDraft": false, "targetCommitish": "%s"}' % fx.COMMIT)
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertIn('already published', out)

    def test_a_draft_for_a_branch_instead_of_a_commit_fails(self):
        (self.release.state / 'release.json').write_text(
            '{"tagName": "v0.1.0", "isDraft": true, "targetCommitish": "main"}')
        passed, out = self.check()
        self.assertFalse(passed)
        self.assertIn('names `main`, not a release commit', out)

    def test_the_command_exits_nonzero_when_a_condition_fails(self):
        def main():
            with contextlib.redirect_stdout(io.StringIO()):
                return check_release.main(['--version', fx.VERSION, '--gh', str(self.release.gh)])
        self.assertEqual(main(), 0)
        self.release.settings['immutable'] = False
        self.release.save_settings()
        self.assertEqual(main(), 1)


if __name__ == '__main__':
    unittest.main()
