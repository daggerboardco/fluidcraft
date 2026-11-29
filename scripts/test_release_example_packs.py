"""The release script packs, checks pins and uploads only with --publish (stand-in gh)."""
import contextlib
import io
import json
import os
from pathlib import Path
import stat
import tempfile
import unittest

import release_example_packs as release

ENTRY = {'id': 'tiny', 'title': 'Tiny', 'description': 'Synthetic.', 'version': '0.1.0',
         'url': 'https://example.org/v0.1.0/tiny-0.1.0.tar.gz', 'size': 4,
         'sha256': '0' * 64}


def executable(path, body):
    path.write_text('#!/usr/bin/env python3\n' + body)
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


class Release(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.built = self.dir / 'built'
        self.built.mkdir()
        (self.built / 'example.json').write_text('{"id": "tiny"}')
        # Stand-in for `fluidcraft example pack`: writes the pack and manifest.
        self.binary = executable(self.dir / 'fluidcraft', f'''
import json, sys
out = sys.argv[sys.argv.index('--out') + 1]
open(out + '/tiny-0.1.0.tar.gz', 'wb').write(b'pack')
json.dump({{'format': 1, 'examples': [{json.dumps(ENTRY)}]}}, open(out + '/tiny-0.1.0.json', 'w'))
''')
        self.log = self.dir / 'gh.log'
        self.gh = executable(self.dir / 'gh', f'''
import os, sys
open({str(self.log)!r}, 'a').write(' '.join(sys.argv[1:]) + '\\n')
sys.exit(0 if 'upload' in sys.argv or os.path.exists({str(self.dir / 'exists')!r}) else 1)
''')
        self.out = self.dir / 'dist'
        self.out.mkdir()

    def run_script(self, pin, *extra):
        catalogue = self.dir / 'catalogue.json'
        catalogue.write_text(json.dumps({'format': 1, 'examples': [pin]}))
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = release.main([str(self.built), '--binary', str(self.binary), '--version',
                                 '0.1.0', '--out', str(self.out), '--catalogue', str(catalogue),
                                 '--gh', str(self.gh), *extra])
        return code, stdout.getvalue(), stderr.getvalue()

    def calls(self):
        return self.log.read_text().splitlines() if self.log.exists() else []

    def test_dry_run_checks_the_pin_and_uploads_nothing(self):
        code, out, _ = self.run_script(ENTRY)
        self.assertEqual(code, 0)
        self.assertIn('matches its pin', out)
        self.assertIn('release upload v0.1.0', out)
        self.assertIn('dry run: nothing uploaded', out)
        self.assertEqual(self.calls(), [])

    def test_a_pack_that_differs_from_its_pin_is_refused(self):
        code, _, err = self.run_script(dict(ENTRY, sha256='1' * 64), '--publish')
        self.assertEqual(code, 1)
        self.assertIn('does not match its pin', err)
        self.assertEqual(self.calls(), [])

    def test_publish_needs_an_existing_release_and_never_creates_one(self):
        code, _, err = self.run_script(ENTRY, '--publish')
        self.assertEqual(code, 1)
        self.assertIn('does not exist', err)
        self.assertEqual(self.calls(), ['release view v0.1.0 --repo daggerboardco/fluidcraft'])
        (self.dir / 'exists').touch()
        self.log.unlink()
        code, _, _ = self.run_script(ENTRY, '--publish')
        self.assertEqual(code, 0)
        calls = self.calls()
        self.assertEqual(calls[0], 'release view v0.1.0 --repo daggerboardco/fluidcraft')
        self.assertTrue(calls[1].startswith('release upload v0.1.0 '))
        self.assertTrue(calls[1].endswith('tiny-0.1.0.tar.gz --repo daggerboardco/fluidcraft'))
        self.assertNotIn('--clobber', calls[1])
        self.assertFalse(any('create' in c for c in calls))


if __name__ == '__main__':
    unittest.main()
