"""Unit tests for the anonymous download check (#97); no network."""
import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

import check_pack_downloads
from check_pack_downloads import check, parse

REDIRECT = 'HTTP/2 302\r\nlocation: https://objects.example/x\r\n\r\nHTTP/2 200\r\ncontent-length: 16305018\r\n\r\n'


class PackDownloads(unittest.TestCase):
    # The two tests of #73, unchanged: without --strict the check is #73's.
    def test_the_last_response_counts_after_redirects(self):
        self.assertEqual(parse(REDIRECT), (200, 16305018))
        self.assertEqual(parse('HTTP/2 404\r\ncontent-length: 9\r\n'), (404, 9))
        self.assertEqual(parse(''), (None, None))

    def test_a_pack_is_ok_only_at_200_with_its_pinned_size(self):
        entry = {'id': 'pipe', 'version': '0.1.0', 'url': 'u', 'size': 16305018}
        self.assertTrue(check([entry], lambda u: (200, 16305018))[0][4])
        self.assertFalse(check([entry], lambda u: (200, 5))[0][4], 'wrong size')
        self.assertFalse(check([entry], lambda u: (404, 9))[0][4], 'private or missing')
        self.assertTrue(check([entry], lambda u: (200, None))[0][4], 'size not sent')

    def test_strict_needs_the_pinned_size_to_be_said(self):
        entry = {'id': 'pipe', 'version': '0.1.0', 'url': 'u', 'size': 16305018}
        self.assertTrue(check([entry], lambda u: (200, 16305018), strict=True)[0][4])
        self.assertFalse(check([entry], lambda u: (200, None), strict=True)[0][4])
        self.assertFalse(check([entry], lambda u: (200, 5), strict=True)[0][4])


# A stand-in curl: answers each URL with the headers in $FAKE_CURL/answers.json
# and logs its arguments.
CURL = '''import json, os, sys
state = os.environ['FAKE_CURL']
open(os.path.join(state, 'args'), 'a').write(json.dumps(sys.argv[1:]) + '\\n')
print(json.load(open(os.path.join(state, 'answers.json'))).get(sys.argv[-1], ''), end='')
'''

PIPE = {'id': 'pipe', 'version': '0.1.0', 'size': 16305018,
        'url': 'https://github.com/example/releases/download/v0.1.0/pipe-0.1.0.tar.gz'}
TINY = {'id': 'tiny', 'version': '0.1.0', 'size': 4,
        'url': 'https://github.com/example/releases/download/v0.1.0/tiny-0.1.0.tar.gz'}


class CommandLine(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix='pack-downloads-'))
        self.addCleanup(shutil.rmtree, self.dir)
        self.curl = self.dir / 'curl'
        self.curl.write_text(f'#!{sys.executable}\n' + CURL)
        self.curl.chmod(0o755)
        self.catalogue = self.dir / 'catalogue.json'
        self.catalogue.write_text(json.dumps({'format': 1, 'examples': [PIPE, TINY]}))
        os.environ['FAKE_CURL'] = str(self.dir)
        self.addCleanup(os.environ.pop, 'FAKE_CURL')

    def run_check(self, answers, *args):
        (self.dir / 'answers.json').write_text(json.dumps(answers))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = check_pack_downloads.main(['--catalogue', str(self.catalogue),
                                              '--curl', str(self.curl), *args])
        return code, out.getvalue()

    def test_every_pack_at_its_pinned_size_passes_and_each_is_listed(self):
        code, out = self.run_check({PIPE['url']: REDIRECT,
                                    TINY['url']: 'HTTP/2 200\r\ncontent-length: 4\r\n'},
                                   '--strict')
        self.assertEqual(code, 0, out)
        self.assertIn('pipe 0.1.0: HTTP 200, 16305018 bytes, ok', out)
        self.assertIn('tiny 0.1.0: HTTP 200, 4 bytes, ok', out)

    def test_one_missing_pack_fails_the_check(self):
        code, out = self.run_check({PIPE['url']: REDIRECT,
                                    TINY['url']: 'HTTP/2 404\r\ncontent-length: 9\r\n'})
        self.assertEqual(code, 1)
        self.assertIn('tiny 0.1.0: HTTP 404, 9 bytes, NOT downloadable anonymously', out)

    def test_a_wrong_size_and_an_unsaid_size_fail_with_strict(self):
        code, out = self.run_check({PIPE['url']: 'HTTP/2 200\r\ncontent-length: 5\r\n',
                                    TINY['url']: 'HTTP/2 200\r\n'}, '--strict')
        self.assertEqual(code, 1)
        self.assertIn('NOT the pinned size (16305018 bytes)', out)
        self.assertIn('NOT checked: the server did not say its size (pinned 4 bytes)', out)
        code, _ = self.run_check({PIPE['url']: REDIRECT, TINY['url']: 'HTTP/2 200\r\n'})
        self.assertEqual(code, 0, 'without --strict an unsaid size passes, as in #73')

    def test_curl_asks_anonymously_for_headers_over_https_only(self):
        self.run_check({PIPE['url']: REDIRECT, TINY['url']: REDIRECT})
        args = json.loads((self.dir / 'args').read_text().splitlines()[0])
        self.assertEqual(args[0], '-q', 'curl reads no ~/.curlrc')
        for flag in ('--head', '--location'):
            self.assertIn(flag, args)
        self.assertEqual(args[args.index('--netrc-file') + 1], '/dev/null')
        self.assertEqual(args[args.index('--proto') + 1], '=https')
        self.assertEqual(args[args.index('--proto-redir') + 1], '=https')
        self.assertFalse([a for a in args if a.lower().startswith(('-u', '--user', '-h',
                                                                     '--header', '--oauth2'))])


if __name__ == '__main__':
    unittest.main()
