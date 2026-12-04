"""Write the AUR package `fluidcraft-bin` (PKGBUILD and .SRCINFO) for a set of release files.

The templates are packaging/aur/fluidcraft-bin/PKGBUILD.in and .SRCINFO.in. This
fills in the version, the download address and the SHA-256 of the binary archive
(`fluidcraft-<version>-x86_64.tar.gz`, scripts/linux_archive.py) found in the
release files folder. The SHA-256 is the archive's own, and must be the one the
folder's SHA256SUMS lists, so a damaged download never gets a PKGBUILD.

The same templates serve CI and the release: the install test passes the
archive's `file://` address, the release its GitHub download (the default).
"""
import argparse
import hashlib
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
TEMPLATES = ROOT / 'packaging/aur/fluidcraft-bin'
REPO = 'daggerboardco/fluidcraft'
ARCHIVE = re.compile(r'^fluidcraft-(?P<version>.+)-x86_64\.tar\.gz$')
# makepkg's pkgver: letters, digits, periods, underscores and plus signs; no
# hyphen, so a pre-release version (0.2.0-rc.1) can't be packaged.
PKGVER = re.compile(r'^[0-9A-Za-z._+]+$')
SHA256 = re.compile(r'^[0-9a-f]{64}$')


class Refused(Exception):
    """The release files can't be packaged; the message says why."""


def release_url(version, name):
    return f'https://github.com/{REPO}/releases/download/v{version}/{name}'


def find_archive(dist):
    names = sorted(p.name for p in Path(dist).iterdir() if ARCHIVE.match(p.name))
    if len(names) != 1:
        found = ', '.join(names) if names else 'none'
        raise Refused(f'expected one fluidcraft-<version>-x86_64.tar.gz in {dist}, found {found}')
    return Path(dist) / names[0]


def listed_sha256(sums_file, name):
    """The SHA-256 that a sha256sum-format file gives for `name`."""
    if not sums_file.is_file():
        raise Refused(f'no SHA256SUMS next to {name}')
    for line in sums_file.read_text().splitlines():
        digest, _, listed = line.partition(' ')
        # sha256sum writes ' ' (text) or '*' (binary) before the name.
        if listed[1:] == name and listed[:1] in (' ', '*'):
            return digest.lower()
    raise Refused(f'SHA256SUMS does not list {name}')


def sha256(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as file:
        for block in iter(lambda: file.read(1 << 20), b''):
            digest.update(block)
    return digest.hexdigest()


def fields(dist, url=None, pkgrel='1'):
    """The template's values for the release files in `dist`."""
    archive = find_archive(dist)
    version = ARCHIVE.match(archive.name).group('version')
    if not PKGVER.match(version):
        raise Refused(f'version {version} is not a package version: a pre-release '
                      'or a version with a hyphen is not packaged')
    if not re.fullmatch(r'[1-9][0-9]*', str(pkgrel)):
        raise Refused(f'pkgrel must be a whole number from 1, not {pkgrel}')
    digest = sha256(archive)
    listed = listed_sha256(archive.parent / 'SHA256SUMS', archive.name)
    if digest != listed:
        raise Refused(f'{archive.name} does not match SHA256SUMS '
                      f'(file {digest}, listed {listed})')
    url = url or release_url(version, archive.name)
    if not (url.startswith('https://') or url.startswith('file:///')):
        raise Refused(f'the download address must be https:// (or file:/// for a test): {url}')
    if not url.endswith('/' + archive.name):
        raise Refused(f'the download address must end in /{archive.name}: {url}')
    if any(c.isspace() or c in '"\'$`\\' for c in url):
        raise Refused(f'the download address has a character a PKGBUILD can not hold: {url}')
    assert SHA256.match(digest)
    return {'PKGVER': version, 'PKGREL': str(pkgrel), 'URL': url, 'SHA256': digest}


def fill(template, values):
    text = template
    for key, value in values.items():
        text = text.replace(f'@{key}@', value)
    left = re.findall(r'@[A-Z0-9_]+@', text)
    if left:
        raise Refused(f'the template has unknown fields: {", ".join(sorted(set(left)))}')
    return text


def render(values):
    """(PKGBUILD, .SRCINFO) text. In the PKGBUILD the version in the address is
    written as $pkgver, as the AUR's maintainers expect; .SRCINFO is expanded."""
    pkgbuild_url = values['URL'].replace(values['PKGVER'], '${pkgver}')
    pkgbuild = fill((TEMPLATES / 'PKGBUILD.in').read_text(), {**values, 'URL': pkgbuild_url})
    srcinfo = fill((TEMPLATES / '.SRCINFO.in').read_text(), values)
    return pkgbuild, srcinfo


def write(dist, out, url=None, pkgrel='1'):
    pkgbuild, srcinfo = render(fields(dist, url, pkgrel))
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    (out / 'PKGBUILD').write_text(pkgbuild)
    (out / '.SRCINFO').write_text(srcinfo)
    return out


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--dist', type=Path, required=True,
                        help='the release files: the binary archive and SHA256SUMS')
    parser.add_argument('--out', type=Path, required=True,
                        help='folder to write PKGBUILD and .SRCINFO in')
    parser.add_argument('--url', help="the archive's download address "
                        '(default: its GitHub release download)')
    parser.add_argument('--pkgrel', default='1',
                        help='package release, raised when only the packaging changes (default 1)')
    args = parser.parse_args(argv)
    try:
        out = write(args.dist, args.out, args.url, args.pkgrel)
    except (Refused, OSError) as error:
        print(f'aur_package: {error}. Nothing was written.', file=sys.stderr)
        return 1
    print(out / 'PKGBUILD')
    print(out / '.SRCINFO')
    return 0


if __name__ == '__main__':
    sys.exit(main())
