"""Check that every pinned example pack downloads anonymously (#97).

For each entry of examples/catalogue.json it asks the release URL for its
headers only (curl -sIL, no credentials: ~/.curlrc and netrc are not read) and
reports the HTTP status and size. While the repository is private every pack
answers 404 to an anonymous request; once the repository and its releases are
public each must answer 200 with the pinned size. Read-only: nothing is
downloaded or uploaded.

    python3 scripts/check_pack_downloads.py            # exit 1 unless all are 200
"""
import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def status(url, curl='curl'):
    """(final HTTP status, Content-Length or None) of an anonymous HEAD."""
    out = subprocess.run(
        [curl, '-q', '--silent', '--head', '--location', '--max-time', '30',
         '--proto', '=https', '--proto-redir', '=https', '--netrc-optional', '--netrc-file', '/dev/null', url],
        capture_output=True, text=True).stdout
    return parse(out)


def parse(headers):
    """The last response's status and length from curl -I output (redirects)."""
    code, length = None, None
    for line in headers.splitlines():
        if line.startswith('HTTP/'):
            parts = line.split()
            code = int(parts[1]) if len(parts) > 1 and parts[1].isdigit() else None
            length = None
        elif line.lower().startswith('content-length:'):
            value = line.split(':', 1)[1].strip()
            length = int(value) if value.isdigit() else None
    return code, length


def check(entries, fetch=status):
    rows = []
    for e in entries:
        code, length = fetch(e['url'])
        ok = code == 200 and (length is None or length == e['size'])
        rows.append((e['id'], e['version'], code, length, ok))
    return rows


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--catalogue', type=Path, default=ROOT / 'examples/catalogue.json')
    args = parser.parse_args()
    entries = json.loads(args.catalogue.read_text())['examples']
    rows = check(entries)
    for pack, version, code, length, ok in rows:
        print(f"{pack} {version}: HTTP {code}, {length if length is not None else '?'} bytes, {'ok' if ok else 'NOT downloadable anonymously'}")
    sys.exit(0 if all(r[4] for r in rows) else 1)
