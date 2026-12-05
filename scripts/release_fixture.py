"""A fake draft release and release commit for the release tool tests, served by
fake_gh.py, with downloads, an example pack and latest.json signed by a throwaway key."""
import json
import os
from pathlib import Path
import shutil
import stat
import sys
import tempfile

import release_draft as rd
import update_manifest

HERE = Path(__file__).resolve().parent
VERSION = '0.1.0'
COMMIT = 'c0ffee' + '0' * 34
NOTES = '### Added\n\n- The first release.'
CHANGELOG = f'# Changelog\n\n## [Unreleased]\n\n## [{VERSION}] - 2027-01-15\n\n{NOTES}\n'
PACK = b'pack'
PACK_NAME = f'tiny-{VERSION}.tar.gz'
KEY_FILE_TEXT = 'The release public key (ML-DSA-87). Text outside the block is ignored.\n\n'


def pin(data=PACK):
    sha256 = __import__('hashlib').sha256(data).hexdigest()
    return {'id': 'tiny', 'title': 'Tiny', 'description': 'Synthetic.', 'version': VERSION,
            'url': f'{update_manifest.release_url(VERSION)}/{PACK_NAME}', 'size': len(data),
            'sha256': sha256}


def executable(path, body):
    path.write_text(f'#!{sys.executable}\n' + body)
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


def fake_gh(path, state):
    """A stand-in `gh` at `path` serving the state folder `state` (fake_gh.py)."""
    return executable(path, f'''
import os, runpy, sys
os.environ['FAKE_GH_STATE'] = {str(state)!r}
sys.path.insert(0, {str(HERE)!r})
runpy.run_path({str(HERE / 'fake_gh.py')!r}, run_name='__main__')
''')


class FakeRepo:
    """The state behind fake_gh.py for the repository's workflow runs and issues only
    (no draft, no keys): `runs` and `issues` as fake_gh.py describes them."""

    def __init__(self, runs=(), issues=(), **settings):
        self.dir = Path(tempfile.mkdtemp(prefix='fake-repo-'))
        self.state = self.dir / 'state'
        (self.state / 'assets').mkdir(parents=True)
        (self.state / 'settings.json').write_text(json.dumps(dict(settings, runs=list(runs))))
        (self.state / 'issues.json').write_text(json.dumps(list(issues)))
        self.gh = fake_gh(self.dir / 'gh', self.state)

    def issues(self):
        return json.loads((self.state / 'issues.json').read_text())

    def calls(self):
        log = self.state / 'calls.log'
        return log.read_text().splitlines() if log.exists() else []

    def remove(self):
        shutil.rmtree(self.dir)


class Keys:
    """Two throwaway key pairs: the release's and another one."""

    def __init__(self):
        self.dir = Path(tempfile.mkdtemp(prefix='release-keys-'))
        self.key, self.public = update_manifest.throwaway_key(self.dir / 'release')
        self.other_key, self.other_public = update_manifest.throwaway_key(self.dir / 'other')

    def remove(self):
        shutil.rmtree(self.dir)


class FakeRelease:
    """The state behind fake_gh.py. By default: a complete, signed draft that passes."""

    def __init__(self, keys, signed=True, packs=True):
        self.keys = keys
        self.dir = Path(tempfile.mkdtemp(prefix='release-draft-'))
        self.state = self.dir / 'state'
        self.assets = self.state / 'assets'
        self.assets.mkdir(parents=True)
        self.commit = self.state / 'commits' / COMMIT
        self.write_commit()
        (self.state / 'release.json').write_text(json.dumps(
            {'tagName': rd.tag(VERSION), 'isDraft': True, 'targetCommitish': COMMIT}))
        self.settings = {'immutable': True, 'tags': [], 'runs': [
            {'workflow': rd.INSTALL_TEST_WORKFLOW, 'headSha': COMMIT, 'status': 'completed',
             'conclusion': 'success', 'event': 'workflow_dispatch', 'databaseId': 1,
             'url': 'https://github.com/example/runs/1'}]}
        self.save_settings()
        for name, data in ((f'Fluidcraft-{VERSION}-x86_64.AppImage', b'appimage'),
                           (f'fluidcraft-{VERSION}-x86_64.tar.gz', b'archive'),
                           ('install.sh', b'#!/bin/sh\n')):
            (self.assets / name).write_bytes(data)
        self.write_manifest()
        if packs:
            (self.assets / PACK_NAME).write_bytes(PACK)
        if signed:
            self.sign()
        self.gh = fake_gh(self.dir / 'gh', self.state)

    def write_commit(self, version=VERSION, changelog=CHANGELOG, public=None, catalogue=None):
        self.commit.mkdir(parents=True, exist_ok=True)
        (self.commit / 'Cargo.toml').write_text(
            f'[package]\nname = "fluidcraft"\nversion = "{version}"\n')
        (self.commit / 'CHANGELOG.md').write_text(changelog)
        (self.commit / 'data').mkdir(exist_ok=True)
        public = self.keys.public if public is None else public
        (self.commit / 'data/update-key.pem').write_text(KEY_FILE_TEXT + public.read_text())
        (self.commit / 'examples').mkdir(exist_ok=True)
        (self.commit / 'examples/catalogue.json').write_text(json.dumps(
            catalogue or {'format': 1, 'examples': [pin()]}))

    def write_manifest(self, version=VERSION, notes=NOTES):
        files = sorted(p for p in self.assets.iterdir()
                       if p.name.startswith(('Fluidcraft-', 'fluidcraft-')) or p.name == 'install.sh')
        data = update_manifest.manifest(version, '2027-01-15', notes, files,
                                        update_manifest.release_url(VERSION))
        (self.assets / rd.MANIFEST).write_text(json.dumps(data, indent=2) + '\n')

    def sign(self, key=None):
        update_manifest.sign(self.assets / rd.MANIFEST, key or self.keys.key)

    def save_settings(self):
        (self.state / 'settings.json').write_text(json.dumps(self.settings))

    def calls(self):
        log = self.state / 'calls.log'
        return log.read_text().splitlines() if log.exists() else []

    def remove(self):
        shutil.rmtree(self.dir)


def has_ml_dsa():
    return update_manifest.supports_ml_dsa() and os.name == 'posix'


def built_example(folder, data=PACK):
    """A built example folder and a stand-in `fluidcraft` that packs it as `data`."""
    folder = Path(folder)
    built = folder / 'built-tiny'
    built.mkdir(parents=True)
    (built / 'example.json').write_text('{"id": "tiny"}')
    entry = pin(data)
    binary = executable(folder / 'fluidcraft', f'''
import json, sys
out = sys.argv[sys.argv.index('--out') + 1]
open(out + '/{PACK_NAME}', 'wb').write({data!r})
json.dump({{'format': 1, 'examples': [{json.dumps(entry)}]}}, open(out + '/tiny-{VERSION}.json', 'w'))
''')
    return built, binary
