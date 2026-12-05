"""The release workflow's steps (docs/adr/0022, step 2): checking the release commit,
writing the release files and latest.json, and creating the draft, against a stand-in
gh serving a fake repository (nothing reaches GitHub)."""
import contextlib
import datetime
import hashlib
import io
import json
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

import install_script
import release_draft as rd
import release_workflow as rw
import update_manifest

HERE = Path(__file__).resolve().parent
KEY = HERE.parent / 'tests' / 'fixtures' / 'update' / 'public.pem'


def write_key(root, key=KEY):
    """The release commit's data/update-key.pem: explanation text and the key."""
    (root / 'data').mkdir(exist_ok=True)
    (root / 'data' / 'update-key.pem').write_text(
        'The release key.\n\n' + (key.read_text() if key else ''))


def release_script(key=KEY, releases=install_script.RELEASES):
    return install_script.render(install_script.TEMPLATE.read_text(), key.read_text(),
                                 install_script.ICON.read_text(), releases)
VERSION = '0.1.0'
NOTES = '### Added\n\n- The first release.'
CHANGELOG = f'# Changelog\n\n## [Unreleased]\n\n## [{VERSION}] - 2027-01-15\n\n{NOTES}\n\n## [0.0.9]\n\n- Old.\n'
DOWNLOADS = (f'Fluidcraft-{VERSION}-x86_64.AppImage', f'fluidcraft-{VERSION}-x86_64.tar.gz',
             'install.sh')


def git(repo, *args):
    return subprocess.run(['git', '-C', str(repo), *args], check=True, capture_output=True,
                          text=True).stdout.strip()


class FakeGitHub:
    """The state behind fake_gh.py: no release and no tag unless a test adds them."""

    def __init__(self, folder):
        self.state = Path(folder) / 'state'
        (self.state / 'assets').mkdir(parents=True)
        self.settings = {'tags': [], 'runs': []}
        self.save()
        self.gh = Path(folder) / 'gh'
        self.gh.write_text(f'''#!{sys.executable}
import os, runpy, sys
os.environ['FAKE_GH_STATE'] = {str(self.state)!r}
sys.path.insert(0, {str(HERE)!r})
runpy.run_path({str(HERE / 'fake_gh.py')!r}, run_name='__main__')
''')
        self.gh.chmod(self.gh.stat().st_mode | stat.S_IXUSR)

    def save(self):
        (self.state / 'settings.json').write_text(json.dumps(self.settings))

    def release(self):
        path = self.state / 'release.json'
        return json.loads(path.read_text()) if path.exists() else None

    def add_release(self, draft=True, commit='b' * 40):
        (self.state / 'release.json').write_text(json.dumps(
            {'tagName': f'v{VERSION}', 'isDraft': draft, 'targetCommitish': commit}))

    def assets(self):
        return sorted(p.name for p in (self.state / 'assets').iterdir())

    def calls(self):
        log = self.state / 'calls.log'
        return log.read_text().splitlines() if log.exists() else []

    def github(self):
        return rd.GitHub(str(self.gh))


class Base(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix='release-workflow-'))
        self.addCleanup(shutil.rmtree, self.dir)
        self.fake = FakeGitHub(self.dir)

    def run_main(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = rw.main([*args, '--gh', str(self.fake.gh)])
        return code, out.getvalue(), err.getvalue()


class CheckTheReleaseCommit(Base):
    def setUp(self):
        super().setUp()
        self.repo = self.dir / 'repo'
        self.repo.mkdir()
        git(self.repo, 'init', '-q', '-b', 'main')
        git(self.repo, 'config', 'user.email', 'test@example.invalid')
        git(self.repo, 'config', 'user.name', 'Test')
        self.commit = self.write()

    def write(self, version=VERSION, changelog=CHANGELOG):
        (self.repo / 'Cargo.toml').write_text(
            f'[package]\nname = "fluidcraft"\nversion = "{version}"\n')
        (self.repo / 'CHANGELOG.md').write_text(changelog)
        if not (self.repo / 'data').exists():
            write_key(self.repo)
        git(self.repo, 'add', '-A')
        git(self.repo, 'commit', '-q', '--allow-empty', '-m', 'release')
        return git(self.repo, 'rev-parse', 'HEAD')

    def check(self, commit=None):
        output = self.dir / 'github-output'
        output.unlink(missing_ok=True)
        code, out, err = self.run_main('check', '--commit', commit or self.commit,
                                       '--root', str(self.repo), '--github-output', str(output))
        return code, out, err, output.read_text() if output.exists() else ''

    def assertRefused(self, reason, commit=None):
        code, out, err, output = self.check(commit)
        self.assertEqual(code, 1, out + err)
        self.assertIn(reason, err)
        self.assertIn('Nothing was built or created.', err)
        self.assertEqual(output, '')

    def test_a_release_commit_with_its_changelog_section_and_no_tag_passes(self):
        code, out, err, output = self.check()
        self.assertEqual(code, 0, out + err)
        self.assertEqual(output, f'version={VERSION}\ntag=v{VERSION}\n')
        self.assertIn(f'OK  the release commit {self.commit} says version {VERSION}', out)
        self.assertIn(f'OK  CHANGELOG.md has a section [{VERSION}]', out)
        self.assertIn('OK  data/update-key.pem holds the release key', out)
        self.assertIn(f'OK  there is no tag v{VERSION}', out)
        self.assertIn(f'OK  there is no release v{VERSION}', out)
        self.assertFalse([c for c in self.fake.calls() if 'create' in c or 'upload' in c])

    def test_a_commit_is_given_as_its_full_sha(self):
        for commit in (self.commit[:7], self.commit.upper(), 'main', 'v0.1.0',
                       self.commit + '0'):
            with self.subTest(commit):
                self.assertRefused('the full 40-character SHA', commit)

    def test_the_checkout_must_be_that_commit(self):
        other = self.commit
        self.write(changelog=CHANGELOG + '\n')
        self.assertRefused(f'the checked-out commit is not {other}', other)

    def test_a_version_without_a_changelog_section_is_refused(self):
        self.commit = self.write(version='0.2.0')
        self.assertRefused('CHANGELOG.md has no section `## [0.2.0]`')

    def test_an_empty_changelog_section_is_refused(self):
        self.commit = self.write(changelog=f'## [{VERSION}] - 2027-01-15\n\n## [0.0.9]\n- x\n')
        self.assertRefused(f'the CHANGELOG section for {VERSION} is empty')

    def test_a_commit_without_the_release_key_is_refused(self):
        # A release's install.sh must hold the release key (install_script.py).
        write_key(self.repo, key=None)
        self.commit = self.write()
        self.assertRefused('data/update-key.pem holds no release key yet')

    def test_a_pre_release_version_is_refused(self):
        self.commit = self.write(version='0.2.0-rc.1',
                                 changelog='## [0.2.0-rc.1]\n\n- Something.\n')
        self.assertRefused('0.2.0-rc.1 is a pre-release')

    def test_a_version_whose_tag_exists_is_refused(self):
        self.fake.settings['tags'] = [f'v{VERSION}']
        self.fake.save()
        self.assertRefused(f'the tag v{VERSION} already exists')

    def test_a_version_that_already_has_a_release_or_draft_is_refused(self):
        for draft in (True, False):
            with self.subTest(draft=draft):
                self.fake.add_release(draft=draft)
                self.assertRefused(f'a release v{VERSION} already exists')


class ReleaseFiles(Base):
    """Writing the draft's files: the downloads, latest.json and fluidcraft-bin's recipe."""

    def setUp(self):
        super().setUp()
        self.dist = self.dir / 'dist'
        self.dist.mkdir()
        self.root = self.dir / 'root'
        self.root.mkdir()
        (self.root / 'CHANGELOG.md').write_text(CHANGELOG)
        write_key(self.root)
        for name in DOWNLOADS:
            (self.dist / name).write_bytes(name.encode() * 3)
        (self.dist / 'install.sh').write_text(release_script())
        self.sums()

    def sums(self):
        lines = [f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}'
                 for p in sorted(self.dist.iterdir()) if p.name != 'SHA256SUMS']
        (self.dist / 'SHA256SUMS').write_text('\n'.join(lines) + '\n')

    def files(self, version=VERSION):
        return self.run_main('files', '--dist', str(self.dist), '--version', version,
                             '--root', str(self.root), '--out', str(self.dir / 'draft'),
                             '--aur', str(self.dir / 'aur'))

    def assertRefused(self, reason, version=VERSION):
        code, out, err = self.files(version)
        self.assertEqual(code, 1, out + err)
        self.assertIn(reason, err)
        self.assertIn('Nothing was written.', err)
        self.assertFalse((self.dir / 'draft').exists())
        self.assertFalse((self.dir / 'aur').exists())

    def test_the_downloads_and_an_unsigned_latest_json_with_the_notes(self):
        code, out, err = self.files()
        self.assertEqual(code, 0, out + err)
        draft = self.dir / 'draft'
        self.assertEqual(sorted(p.name for p in draft.iterdir()),
                         sorted([*DOWNLOADS, 'latest.json']))
        manifest = json.loads((draft / 'latest.json').read_text())
        self.assertEqual(manifest['format'], 1)
        self.assertEqual(manifest['version'], VERSION)
        self.assertEqual(manifest['date'], '2027-01-15')
        self.assertEqual(manifest['notes'], NOTES)
        self.assertEqual([d['name'] for d in manifest['downloads']], list(DOWNLOADS))
        for d in manifest['downloads']:
            data = (self.dist / d['name']).read_bytes()
            self.assertEqual((draft / d['name']).read_bytes(), data)
            self.assertEqual(d['sha256'], hashlib.sha256(data).hexdigest())
            self.assertEqual(d['size'], len(data))
            self.assertEqual(d['url'], f'https://github.com/daggerboardco/fluidcraft/releases/'
                                       f'download/v{VERSION}/{d["name"]}')
        self.assertFalse((draft / 'latest.json.sig').exists(), 'never signed')
        # The pre-publish check's own reading of these files passes.
        rd.check_downloads(rd.read_manifest(draft / 'latest.json'), draft, VERSION)

    def test_fluidcraft_bins_recipe_names_the_archives_release_address_and_sha256(self):
        code, out, err = self.files()
        self.assertEqual(code, 0, out + err)
        pkgbuild = (self.dir / 'aur/PKGBUILD').read_text()
        archive = self.dist / f'fluidcraft-{VERSION}-x86_64.tar.gz'
        self.assertIn(hashlib.sha256(archive.read_bytes()).hexdigest(), pkgbuild)
        self.assertIn(f'pkgver={VERSION}', pkgbuild)
        srcinfo = (self.dir / 'aur/.SRCINFO').read_text()
        self.assertIn(f'releases/download/v{VERSION}/{archive.name}', srcinfo)
        self.assertNotIn('PKGBUILD', [p.name for p in (self.dir / 'draft').iterdir()],
                         'the recipe is not a release file')

    def test_without_a_date_in_the_heading_latest_json_has_todays(self):
        (self.root / 'CHANGELOG.md').write_text(CHANGELOG.replace(' - 2027-01-15', ''))
        code, out, err = self.files()
        self.assertEqual(code, 0, out + err)
        manifest = json.loads((self.dir / 'draft/latest.json').read_text())
        self.assertEqual(manifest['date'],
                         datetime.datetime.now(datetime.timezone.utc).date().isoformat())

    def test_an_install_script_without_the_release_key_is_refused(self):
        other = self.dir / 'other.pem'
        other.write_text(KEY.read_text().replace('A', 'B', 1))
        for script, reason in (
                (release_script(key=other), 'does not hold the release key'),
                (release_script(releases='http://127.0.0.1:8000/x'), 'does not read the newest')):
            with self.subTest(reason):
                (self.dist / 'install.sh').write_text(script)
                self.sums()
                self.assertRefused(reason)

    def test_a_file_that_does_not_match_sha256sums_is_refused(self):
        (self.dist / 'install.sh').write_bytes(b'changed')
        self.assertRefused('install.sh does not match SHA256SUMS')

    def test_a_missing_or_unexpected_file_is_refused(self):
        (self.dist / 'install.sh').unlink()
        self.sums()
        self.assertRefused('missing install.sh')
        (self.dist / 'install.sh').write_bytes(b'x')
        (self.dist / 'notes.txt').write_bytes(b'x')
        self.sums()
        self.assertRefused('not expected notes.txt')

    def test_files_of_another_version_are_refused(self):
        self.assertRefused('missing Fluidcraft-0.2.0-x86_64.AppImage', version='0.2.0')


class CreateTheDraft(Base):
    COMMIT = 'c0ffee' + '0' * 34

    def setUp(self):
        super().setUp()
        self.files = self.dir / 'draft'
        self.files.mkdir()
        for name in DOWNLOADS:
            (self.files / name).write_bytes(name.encode())
        data = rd.update_manifest.manifest(VERSION, '2027-01-15', NOTES,
                                           [self.files / n for n in DOWNLOADS],
                                           update_manifest.release_url(VERSION))
        (self.files / 'latest.json').write_text(json.dumps(data, indent=2) + '\n')

    def draft(self):
        return self.run_main('draft', '--version', VERSION, '--commit', self.COMMIT,
                             '--files', str(self.files))

    def assertNothingCreated(self, code, out, err, reason):
        self.assertEqual(code, 1, out + err)
        self.assertIn(reason, err)
        self.assertIn('Nothing was created.', err)

    def test_a_draft_for_the_commit_with_exactly_latest_json_and_its_downloads(self):
        code, out, err = self.draft()
        self.assertEqual(code, 0, out + err)
        release = self.fake.release()
        self.assertTrue(release['isDraft'])
        self.assertEqual(release['targetCommitish'], self.COMMIT)
        self.assertEqual(release['tagName'], f'v{VERSION}')
        self.assertEqual(release['name'], f'Fluidcraft {VERSION}')
        self.assertEqual((self.fake.state / 'notes.md').read_text(), NOTES + '\n')
        self.assertEqual(self.fake.assets(), sorted([*DOWNLOADS, 'latest.json']))
        self.assertIn(f'OK  the draft v{VERSION} is for {self.COMMIT} and has 4 files', out)
        self.assertIn('Not signed and not published', out)

    def test_it_never_signs_publishes_or_tags(self):
        self.draft()
        calls = self.fake.calls()
        create = [c for c in calls if c.startswith('release create')]
        self.assertEqual(len(create), 1, calls)
        self.assertIn('--draft', create[0].split())
        for word in ('edit', 'upload', 'sig', 'git/refs', '--latest', '--clobber'):
            self.assertFalse([c for c in calls if word in c], (word, calls))

    def test_an_existing_release_or_tag_is_refused_before_anything_is_created(self):
        self.fake.add_release(draft=True)
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, f'a release v{VERSION} already exists')
        self.assertFalse([c for c in self.fake.calls() if 'create' in c or 'delete' in c])
        (self.fake.state / 'release.json').unlink()
        self.fake.settings['tags'] = [f'v{VERSION}']
        self.fake.save()
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, f'the tag v{VERSION} already exists')
        self.assertIsNone(self.fake.release())

    def test_files_that_do_not_match_latest_json_are_refused(self):
        (self.files / 'install.sh').write_bytes(b'changed')
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, 'install.sh does not match latest.json')
        (self.files / 'install.sh').write_bytes(b'install.sh')
        (self.files / 'PKGBUILD').write_bytes(b'x')
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, 'not listed in latest.json: PKGBUILD')
        self.assertIsNone(self.fake.release())

    def test_a_signature_is_never_attached(self):
        (self.files / 'latest.json.sig').write_bytes(b'x')
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, 'latest.json.sig')

    def test_an_upload_that_fails_part_way_leaves_no_draft(self):
        self.fake.settings['fail_upload'] = 'install.sh'
        self.fake.save()
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, 'upload of install.sh failed')
        self.assertIn(f'The incomplete draft v{VERSION} was deleted.', err)
        self.assertIsNone(self.fake.release())
        self.assertEqual(self.fake.assets(), [])

    def test_a_draft_that_reads_back_without_a_file_is_deleted(self):
        self.fake.settings['lose_upload'] = 'install.sh'
        self.fake.save()
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, f'the draft v{VERSION} reads back as')
        self.assertIn(f'The incomplete draft v{VERSION} was deleted.', err)
        self.assertIsNone(self.fake.release())

    def test_a_release_that_reads_back_published_is_reported_and_left_alone(self):
        self.fake.settings['ignore_draft'] = True
        self.fake.save()
        code, out, err = self.draft()
        self.assertEqual(code, 1, out + err)
        self.assertIn('reads back as draft=False', err)
        self.assertIn("is not this run's draft; it was left alone: check it by hand", err)
        self.assertFalse([c for c in self.fake.calls() if c.startswith('release delete')])

    def test_a_draft_that_cannot_be_deleted_again_is_reported(self):
        self.fake.settings['fail_upload'] = 'install.sh'
        self.fake.settings['fail_delete'] = True
        self.fake.save()
        code, out, err = self.draft()
        self.assertEqual(code, 1)
        self.assertIn(f'delete the draft v{VERSION} by hand', err)

    def test_a_short_or_unknown_commit_is_refused(self):
        self.COMMIT = 'c0ffee'
        code, out, err = self.draft()
        self.assertNothingCreated(code, out, err, 'the full 40-character SHA')


if __name__ == '__main__':
    unittest.main()
