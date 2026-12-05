"""Write and sign the release's update manifest, latest.json (docs/adr/0021).

    update_manifest.py write --version 0.1.0 --date 2027-01-15 --out dist/latest.json FILE...
    update_manifest.py sign --key key.pem dist/latest.json
    update_manifest.py verify --public-key public.pem dist/latest.json
    update_manifest.py throwaway-key --out DIR

`write` takes the notes from that version's CHANGELOG section and lists each
FILE with its name, download URL, SHA-256 and size. `sign` signs the exact
bytes of latest.json with ML-DSA-87 through OpenSSL (3.5 or newer) into
latest.json.sig and checks the new signature before it returns. `verify`
checks a signature against a public key. `throwaway-key` makes a key pair for
tests and CI; the release key stays offline with the maintainer (ADR 0019).

The app checks latest.json.sig against the public key built into it
(src/update.rs) before it reads anything in latest.json.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
FORMAT = 1
REPO = 'daggerboardco/fluidcraft'
ALGORITHM = 'ML-DSA-87'
VERSION = re.compile(r'^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-[0-9A-Za-z.-]+)?$')


class ManifestError(Exception):
    """A refusal, with what to do instead."""


def changelog_section(text, version):
    """The body of `## [version]` in a Keep a Changelog file, trimmed."""
    lines = text.splitlines()
    start = None
    for i, line in enumerate(lines):
        if re.match(rf'^## \[{re.escape(version)}\](\s|$)', line):
            start = i + 1
            break
    if start is None:
        raise ManifestError(f'CHANGELOG.md has no section `## [{version}]`; '
                            'the release pull request adds it')
    end = next((i for i in range(start, len(lines)) if lines[i].startswith('## ')), len(lines))
    notes = '\n'.join(lines[start:end]).strip()
    if not notes:
        raise ManifestError(f'the CHANGELOG section for {version} is empty')
    return notes


def release_url(version, name=''):
    """The address of the release file `name` of `version` on GitHub; without a
    name, the folder the release's files download from (no slash at the end)."""
    return f'https://github.com/{REPO}/releases/download/v{version}/{name}'.rstrip('/')


def digest(path):
    """The SHA-256 (hex) and size in bytes of the file at `path`."""
    sha = hashlib.sha256()
    size = 0
    with open(path, 'rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            sha.update(block)
            size += len(block)
    return sha.hexdigest(), size


def check_version(version):
    if not VERSION.match(version):
        raise ManifestError(f'`{version}` is not a version number like 0.1.0')


def release_version(version):
    """`version` if it can be released: a version number with no pre-release part.
    The update button never offers a pre-release and fluidcraft-bin can't package one."""
    check_version(version)
    if '-' in version:
        raise ManifestError(f'{version} is a pre-release version; the update button never '
                            'offers one and fluidcraft-bin can\'t package one, so it is not '
                            'released')
    return version


def manifest(version, date, notes, files, base_url):
    """The manifest as a dict; `files` are local paths, listed by name."""
    check_version(version)
    if not re.match(r'^\d{4}-\d{2}-\d{2}$', date):
        raise ManifestError(f'`{date}` is not a date like 2027-01-15')
    if not files:
        raise ManifestError('no download files given')
    downloads = []
    names = set()
    for path in map(Path, files):
        if path.name in names:
            raise ManifestError(f'{path.name} is listed twice')
        names.add(path.name)
        sha256, size = digest(path)
        downloads.append({'name': path.name, 'url': f"{base_url.rstrip('/')}/{path.name}",
                          'sha256': sha256, 'size': size})
    return {'format': FORMAT, 'version': version, 'date': date, 'notes': notes,
            'downloads': downloads}


def write(args):
    check_version(args.version)
    changelog = Path(args.changelog).read_text(encoding='utf-8')
    base = args.base_url or release_url(args.version)
    data = manifest(args.version, args.date, changelog_section(changelog, args.version),
                    args.files, base)
    out = Path(args.out)
    out.write_text(json.dumps(data, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
    print(f'{out}: version {args.version}, {len(data["downloads"])} download(s)')


def openssl(openssl_bin, *args, **kwargs):
    try:
        return subprocess.run([openssl_bin, *args], **kwargs)
    except FileNotFoundError:
        raise ManifestError(f'`{openssl_bin}` was not found; ML-DSA-87 needs OpenSSL 3.5 or newer')


def supports_ml_dsa(openssl_bin='openssl'):
    """Whether this OpenSSL can sign with ML-DSA-87 (3.5 or newer)."""
    try:
        listed = subprocess.run([openssl_bin, 'list', '-signature-algorithms'],
                                capture_output=True, text=True)
    except FileNotFoundError:
        return False
    return listed.returncode == 0 and ALGORITHM in listed.stdout


def verify(manifest_path, signature_path, public_key, openssl_bin='openssl'):
    """Whether `signature_path` is a valid signature of `manifest_path`."""
    checked = openssl(openssl_bin, 'pkeyutl', '-verify', '-pubin', '-inkey', str(public_key),
                      '-rawin', '-in', str(manifest_path), '-sigfile', str(signature_path),
                      capture_output=True)
    return checked.returncode == 0


def sign(manifest_path, key, openssl_bin='openssl'):
    """Signs `manifest_path` into `<manifest>.sig`, then checks the signature with
    the key's own public half. OpenSSL asks for the key's password, if any."""
    manifest_path = Path(manifest_path)
    if not supports_ml_dsa(openssl_bin):
        raise ManifestError(f'this OpenSSL cannot sign with {ALGORITHM}; use OpenSSL 3.5 or newer')
    signature = manifest_path.with_name(manifest_path.name + '.sig')
    public = manifest_path.with_name(manifest_path.name + '.public.pem')
    try:
        if openssl(openssl_bin, 'pkeyutl', '-sign', '-inkey', str(key), '-rawin',
                   '-in', str(manifest_path), '-out', str(signature)).returncode != 0:
            raise ManifestError('OpenSSL could not sign; nothing was signed')
        if openssl(openssl_bin, 'pkey', '-in', str(key), '-pubout', '-out', str(public),
                   stdout=subprocess.DEVNULL).returncode != 0:
            raise ManifestError('OpenSSL could not read the public key from the signing key')
        if not verify(manifest_path, signature, public, openssl_bin):
            raise ManifestError('the new signature does not check out; it was deleted')
    except BaseException:
        signature.unlink(missing_ok=True)
        raise
    finally:
        public.unlink(missing_ok=True)
    return signature


def throwaway_key(out, openssl_bin='openssl'):
    """A new key pair `key.pem` and `public.pem` in `out`, for tests and CI only."""
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    key, public = out / 'key.pem', out / 'public.pem'
    if openssl(openssl_bin, 'genpkey', '-algorithm', ALGORITHM, '-out', str(key),
               capture_output=True).returncode != 0:
        raise ManifestError(f'OpenSSL could not make an {ALGORITHM} key; use OpenSSL 3.5 or newer')
    openssl(openssl_bin, 'pkey', '-in', str(key), '-pubout', '-out', str(public), check=True)
    return key, public


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                      formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--openssl', default='openssl')
    sub = parser.add_subparsers(dest='command', required=True)
    w = sub.add_parser('write', help='write latest.json')
    w.add_argument('--version', required=True)
    w.add_argument('--date', required=True, help='release date, YYYY-MM-DD')
    w.add_argument('--changelog', type=Path, default=ROOT / 'CHANGELOG.md')
    w.add_argument('--base-url', help='download folder URL (default: the release v<version>)')
    w.add_argument('--out', type=Path, required=True)
    w.add_argument('files', nargs='+', type=Path)
    s = sub.add_parser('sign', help='sign latest.json into latest.json.sig')
    s.add_argument('--key', type=Path, required=True)
    s.add_argument('manifest', type=Path)
    v = sub.add_parser('verify', help='check latest.json.sig against a public key')
    v.add_argument('--public-key', type=Path, required=True)
    v.add_argument('--signature', type=Path, help='default: <manifest>.sig')
    v.add_argument('manifest', type=Path)
    t = sub.add_parser('throwaway-key', help='make a key pair for tests and CI')
    t.add_argument('--out', type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == 'write':
            write(args)
        elif args.command == 'sign':
            print(f'signed: {sign(args.manifest, args.key, args.openssl)}')
        elif args.command == 'verify':
            signature = args.signature or args.manifest.with_name(args.manifest.name + '.sig')
            if not verify(args.manifest, signature, args.public_key, args.openssl):
                print(f'{signature}: the signature does not match', file=sys.stderr)
                return 1
            print(f'{signature}: signature verified')
        else:
            key, public = throwaway_key(args.out, args.openssl)
            print(f'throwaway key: {key}, public key: {public}')
    except ManifestError as e:
        print(f'refused: {e}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
