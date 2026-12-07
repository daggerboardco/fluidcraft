"""The draft release and the release commit, read through `gh`, and the checks that the
signing script (sign_release.py) and the pre-publish check (check_release.py) share
(docs/adr/0022, steps 3 and 4).

Every GitHub call goes through the GitHub class, which runs `gh`. Tests point it at a
stand-in `gh` that serves a fake draft folder; nothing here talks to GitHub directly.
Each check raises ReleaseError with a plain sentence when it fails and returns a short
description of what it checked when it passes.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib

import update_manifest

REPO = update_manifest.REPO
# The workflow whose successful run on the release commit the pre-publish check
# requires: the install test (#110, #115). One name, used nowhere else.
INSTALL_TEST_WORKFLOW = 'install-test.yml'
# The release workflow (#115). It is started by hand on main with the release commit
# as its input, so its runs are on main's tip, not on that commit: each run is named
# after the commit instead (its `run-name`), and that name is how its run is found.
# It calls the install test, so its successful run is the release commit's install test.
RELEASE_WORKFLOW = 'release.yml'
RELEASE_RUN_NAME = 'Release {commit}'
# The release workflow's run counts only from this branch, started by hand.
RELEASE_BRANCH = 'main'
MANIFEST = 'latest.json'
SIGNATURE = 'latest.json.sig'
PUBLIC_KEY = 'data/update-key.pem'
CATALOGUE = 'examples/catalogue.json'
# The downloads every release's latest.json must list: the AppImage and the binary
# archive (#106) and the install script the README's command runs (#110). Further
# downloads (SHA256SUMS) are allowed when latest.json lists them.
RELEASE_FILES = ('Fluidcraft-{version}-x86_64.AppImage', 'fluidcraft-{version}-x86_64.tar.gz',
                 'install.sh')
# Read with an admin-read token when set: GitHub's immutable-releases endpoint needs
# Administration read, which a workflow's own token can't have.
SETTINGS_TOKEN_ENV = 'RELEASE_SETTINGS_TOKEN'
COMMIT = re.compile(r'^[0-9a-f]{40}$')
PEM_BLOCK = re.compile(r'-----BEGIN PUBLIC KEY-----.+?-----END PUBLIC KEY-----', re.S)


class ReleaseError(Exception):
    """A check that failed, in a sentence that says what is wrong."""


def tag(version):
    return f'v{version}'


class GitHub:
    """The repository's releases, settings and workflow runs, through `gh`."""

    def __init__(self, gh='gh', repo=REPO):
        self.gh = gh
        self.repo = repo

    def _gh(self, *args, env=None, text=True):
        try:
            return subprocess.run([self.gh, *args], capture_output=True, text=text, env=env)
        except FileNotFoundError:
            raise ReleaseError(f'`{self.gh}` was not found; install the GitHub CLI and log in')

    def _ok(self, done, what):
        if done.returncode != 0:
            err = done.stderr if isinstance(done.stderr, str) else done.stderr.decode(errors='replace')
            raise ReleaseError(f'{what} failed: {err.strip() or f"gh exited with {done.returncode}"}')
        return done.stdout

    @staticmethod
    def _not_found(done):
        err = done.stderr if isinstance(done.stderr, str) else done.stderr.decode(errors='replace')
        return done.returncode != 0 and '(HTTP 404)' in err

    def release(self, name):
        """The release `name` (a draft is found by its pending tag), or None."""
        done = self._gh('release', 'view', name, '--repo', self.repo,
                        '--json', 'tagName,isDraft,targetCommitish,assets')
        if done.returncode != 0 and 'release not found' in done.stderr:
            return None
        return json.loads(self._ok(done, f'reading the release {name}'))

    def download(self, name, folder):
        self._ok(self._gh('release', 'download', name, '--repo', self.repo, '--dir', str(folder)),
                 f'downloading the files of {name}')

    def upload(self, name, paths):
        """Uploads; never replaces an asset that is already there (no --clobber)."""
        self._ok(self._gh('release', 'upload', name, *map(str, paths), '--repo', self.repo),
                 f'uploading to {name}')

    def file(self, commit, path):
        """The bytes of `path` in `commit`."""
        done = self._gh('api', '-H', 'Accept: application/vnd.github.raw+json',
                        f'repos/{self.repo}/contents/{path}?ref={commit}', text=False)
        if self._not_found(done):
            raise ReleaseError(f'{path} does not exist in the release commit {commit}')
        return self._ok(done, f'reading {path} of {commit}')

    def tag_exists(self, name):
        done = self._gh('api', f'repos/{self.repo}/git/ref/tags/{name}')
        if self._not_found(done):
            return False
        self._ok(done, f'looking up the tag {name}')
        return True

    def immutable_releases(self):
        """Whether immutable releases are on (GitHub answers 404 when they are off)."""
        env = None
        if os.environ.get(SETTINGS_TOKEN_ENV):
            env = dict(os.environ, GH_TOKEN=os.environ[SETTINGS_TOKEN_ENV])
        done = self._gh('api', f'repos/{self.repo}/immutable-releases', env=env)
        if self._not_found(done):
            return False
        return json.loads(self._ok(done, 'reading the immutable releases setting')).get('enabled') is True

    def runs(self, workflow, commit=None):
        """The runs of `workflow` (on `commit`, if given), newest first."""
        on = ('--commit', commit) if commit else ()
        done = self._gh('run', 'list', '--repo', self.repo, '--workflow', workflow, *on,
                        '--limit', '100', '--json',
                        'databaseId,headSha,headBranch,displayTitle,status,conclusion,event,url')
        return json.loads(self._ok(done, f'listing the runs of {workflow}'))

    def last_run(self, workflow, event, branch):
        """The newest successful run of `workflow` started by `event` on `branch`, or None."""
        done = self._gh('run', 'list', '--repo', self.repo, '--workflow', workflow,
                        '--event', event, '--branch', branch, '--status', 'success',
                        '--limit', '1', '--json', 'databaseId,headSha,url')
        runs = json.loads(self._ok(done, f'listing the runs of {workflow}'))
        return runs[0] if runs else None

    def issues(self, title):
        """Issues, open or closed, whose title is exactly `title`. GitHub's search also
        finds titles that merely contain its words; those are left out here."""
        done = self._gh('issue', 'list', '--repo', self.repo, '--state', 'all',
                        '--search', f'"{title}" in:title', '--limit', '100',
                        '--json', 'number,title,state,url')
        found = json.loads(self._ok(done, f'looking for the issue "{title}"'))
        return [i for i in found if i.get('title') == title]

    def create_issue(self, title, body, labels=()):
        """Opens an issue with these labels; returns its address."""
        flags = [a for label in labels for a in ('--label', label)]
        return self._ok(self._gh('issue', 'create', '--repo', self.repo, '--title', title,
                                 '--body-file', str(body), *flags),
                        f'opening the issue "{title}"').strip()

    def add_labels(self, number, labels):
        flags = [a for label in labels for a in ('--add-label', label)]
        self._ok(self._gh('issue', 'edit', str(number), '--repo', self.repo, *flags),
                 f'labelling issue #{number}')

    def reopen_issue(self, number):
        self._ok(self._gh('issue', 'reopen', str(number), '--repo', self.repo),
                 f'reopening issue #{number}')

    def comment_issue(self, number, body):
        """Comments on an issue; returns the comment's address."""
        return self._ok(self._gh('issue', 'comment', str(number), '--repo', self.repo,
                                 '--body-file', str(body)),
                        f'commenting on issue #{number}').strip()

    def create_draft(self, name, commit, title, notes, paths):
        """Creates the draft release `name` for `commit` with these files. A draft has no
        tag: GitHub creates the tag when the draft is published."""
        self._ok(self._gh('release', 'create', name, *map(str, paths), '--repo', self.repo,
                          '--draft', '--target', commit, '--title', title,
                          '--notes-file', str(notes)),
                 f'creating the draft {name}')

    def delete_draft(self, name):
        """Deletes the draft `name` (its tag, which a draft doesn't have, is left alone)."""
        self._ok(self._gh('release', 'delete', name, '--repo', self.repo, '--yes'),
                 f'deleting the draft {name}')


class Draft:
    """The draft release `v<version>`: its commit and the names of its files."""

    def __init__(self, version, commit, assets):
        self.version = version
        self.tag = tag(version)
        self.commit = commit
        self.assets = assets


def draft(github, version):
    update_manifest.check_version(version)
    release = github.release(tag(version))
    if release is None:
        raise ReleaseError(f'there is no draft release {tag(version)}; the release workflow '
                           'creates it')
    if not release.get('isDraft'):
        raise ReleaseError(f'{tag(version)} is already published, not a draft')
    commit = release.get('targetCommitish', '')
    if not COMMIT.match(commit):
        raise ReleaseError(f'the draft {tag(version)} names `{commit}`, not a release commit; '
                           'the release workflow creates it for one commit')
    return Draft(version, commit, sorted(a['name'] for a in release.get('assets', [])))


class Commit:
    """The files of the release commit that the checks compare against."""

    def __init__(self, github, commit):
        self.github = github
        self.commit = commit

    def text(self, path):
        return self.github.file(self.commit, path).decode('utf-8')

    def version(self):
        try:
            return tomllib.loads(self.text('Cargo.toml'))['package']['version']
        except (tomllib.TOMLDecodeError, KeyError) as e:
            raise ReleaseError(f'the release commit\'s Cargo.toml has no package version ({e})')

    def changelog(self):
        return self.text('CHANGELOG.md')

    def catalogue(self):
        return self.text(CATALOGUE)

    def public_key(self, folder):
        """The release commit's public key as a PEM file in `folder`."""
        block = PEM_BLOCK.search(self.text(PUBLIC_KEY))
        if not block:
            raise ReleaseError(f'{PUBLIC_KEY} in the release commit holds no public key; '
                               'commit the release key\'s public half first (docs/adr/0022)')
        path = Path(folder) / 'release-public.pem'
        path.write_text(block.group(0) + '\n')
        return path


def pins(catalogue_text, version):
    """{asset name: catalogue entry} for the example packs released with `version`."""
    prefix = update_manifest.release_url(version) + '/'
    try:
        examples = json.loads(catalogue_text)['examples']
    except (json.JSONDecodeError, KeyError, TypeError) as e:
        raise ReleaseError(f'{CATALOGUE} in the release commit cannot be read ({e})')
    return {e['url'][len(prefix):]: e for e in examples
            if e.get('url', '').startswith(prefix) and '/' not in e['url'][len(prefix):]}


def read_manifest(path):
    try:
        data = json.loads(Path(path).read_text(encoding='utf-8'))
    except FileNotFoundError:
        raise ReleaseError(f'the draft has no {MANIFEST}')
    except (json.JSONDecodeError, UnicodeDecodeError) as e:
        raise ReleaseError(f'{MANIFEST} is not valid JSON ({e})')
    if not isinstance(data, dict) or data.get('format') != update_manifest.FORMAT:
        raise ReleaseError(f'{MANIFEST} is not format {update_manifest.FORMAT}')
    downloads = data.get('downloads')
    if not isinstance(downloads, list) or not all(
            isinstance(d, dict) and {'name', 'url', 'sha256', 'size'} <= d.keys()
            for d in downloads):
        raise ReleaseError(f'{MANIFEST} does not list its downloads with name, URL, SHA-256 '
                           'and size')
    return data


def download_names(manifest):
    return [d['name'] for d in manifest['downloads']]


def check_downloads(manifest, folder, version):
    """Each download in latest.json is in `folder` with that SHA-256 and size, at that
    release's address, and the release's own files are among them."""
    names = download_names(manifest)
    if len(set(names)) != len(names):
        raise ReleaseError(f'{MANIFEST} lists a file twice')
    for required in RELEASE_FILES:
        name = required.format(version=version)
        if name not in names:
            raise ReleaseError(f'{MANIFEST} does not list {name}')
    for d in manifest['downloads']:
        name = d['name']
        if name in (MANIFEST, SIGNATURE) or '/' in name or name.startswith('.'):
            raise ReleaseError(f'{MANIFEST} lists `{name}`, which is not a download')
        url = update_manifest.release_url(version, name)
        if d['url'] != url:
            raise ReleaseError(f'{MANIFEST} gives {name} the address {d["url"]}, not {url}')
        path = Path(folder) / name
        if not path.is_file():
            raise ReleaseError(f'{name} is listed in {MANIFEST} but not attached to the draft')
        sha256, size = update_manifest.digest(path)
        if sha256 != d['sha256'] or size != d['size']:
            raise ReleaseError(f'{name} does not match {MANIFEST}: it is {size} bytes with '
                               f'SHA-256 {sha256}; {MANIFEST} says {d["size"]} bytes with '
                               f'SHA-256 {d["sha256"]}')
    return f'{len(names)} download(s) match {MANIFEST}'


def check_version(manifest, version, cargo_version):
    if manifest.get('version') != version:
        raise ReleaseError(f'{MANIFEST} says version {manifest.get("version")}, but the draft '
                           f'is {tag(version)}')
    if cargo_version != version:
        raise ReleaseError(f'the release commit\'s Cargo.toml says version {cargo_version}, but '
                           f'the draft is {tag(version)}')
    return f'{MANIFEST}, the tag and Cargo.toml all say {version}'


def check_notes(manifest, changelog, version):
    try:
        section = update_manifest.changelog_section(changelog, version)
    except update_manifest.ManifestError as e:
        raise ReleaseError(str(e))
    if manifest.get('notes') != section:
        raise ReleaseError(f'the notes in {MANIFEST} differ from the CHANGELOG section '
                           f'[{version}] of the release commit')
    return f'the notes match the CHANGELOG section [{version}]'


def check_pack(path, pin):
    sha256, size = update_manifest.digest(path)
    if sha256 != pin['sha256'] or size != pin['size']:
        raise ReleaseError(f'{Path(path).name} is {size} bytes with SHA-256 {sha256}; the '
                           f'catalogue pins {pin["size"]} bytes with SHA-256 {pin["sha256"]}')


def check_packs(folder, pinned):
    for name, pin in sorted(pinned.items()):
        path = Path(folder) / name
        if not path.is_file():
            raise ReleaseError(f'the example pack {name} is not attached to the draft')
        check_pack(path, pin)
    return f'{len(pinned)} example pack(s) match the catalogue'


def check_signature(folder, public_key, openssl_bin='openssl'):
    signature = Path(folder) / SIGNATURE
    if not signature.is_file():
        raise ReleaseError(f'the draft has no {SIGNATURE}; run the signing script')
    if not update_manifest.verify(Path(folder) / MANIFEST, signature, public_key, openssl_bin):
        raise ReleaseError(f'{SIGNATURE} does not check out against the public key in the '
                           'release commit')
    return f'{SIGNATURE} checks out against {PUBLIC_KEY} of the release commit'


def check_exact_files(assets, manifest, pinned):
    expected = set(download_names(manifest)) | {MANIFEST, SIGNATURE} | set(pinned)
    missing = sorted(expected - set(assets))
    extra = sorted(set(assets) - expected)
    if missing or extra:
        parts = []
        if missing:
            parts.append('missing ' + ', '.join(missing))
        if extra:
            parts.append('not expected ' + ', '.join(extra))
        raise ReleaseError('the draft\'s files differ: ' + '; '.join(parts))
    return f'{len(expected)} files: the downloads, {MANIFEST}, {SIGNATURE} and the packs'


def check_install_test(github, commit):
    """A successful install test on `commit`: a run of the install test workflow itself
    on that commit, or the release workflow's run for it, which calls the install test.
    A workflow another one calls has no run of its own (its jobs belong to the caller's
    run), so the release workflow's install test is found through the release run.
    That run counts only if it was started by hand on main: a run from another branch
    runs that branch's workflow files, which need not run the tests."""
    def url(run):
        return f': {run["url"]}' if run.get('url') else ''

    passed = [r for r in github.runs(INSTALL_TEST_WORKFLOW, commit)
              if r.get('headSha') == commit and r.get('conclusion') == 'success']
    if passed:
        return f'{INSTALL_TEST_WORKFLOW} passed on {commit}{url(passed[0])}'
    name = RELEASE_RUN_NAME.format(commit=commit)
    passed = [r for r in github.runs(RELEASE_WORKFLOW)
              if r.get('displayTitle') == name and r.get('conclusion') == 'success'
              and r.get('headBranch') == RELEASE_BRANCH and r.get('event') == 'workflow_dispatch']
    if passed:
        return (f'the release workflow ({RELEASE_WORKFLOW}), which runs {INSTALL_TEST_WORKFLOW}, '
                f'passed for {commit}{url(passed[0])}')
    raise ReleaseError(f'no successful run of {INSTALL_TEST_WORKFLOW} on {commit}, and no '
                       f'successful run "{name}" of the release workflow ({RELEASE_WORKFLOW}) '
                       f'started by hand on {RELEASE_BRANCH}')


def work_folder():
    return tempfile.TemporaryDirectory(prefix='fluidcraft-release-')
