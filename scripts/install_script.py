"""Write the release's install script, install.sh (docs/adr/0019).

    install_script.py --out dist/install.sh
    install_script.py --test-key public.pem [--release-url URL] --out install.sh

It is packaging/linux/install.sh with three things put in when it is written:
where it reads the newest release (GitHub's latest release), the update signing
key's public PEM block, and the icon (packaging/linux/fluidcraft.svg). The
script reads no variables that change these, and needs no other file, so it
can run as `wget -qO- <url> | sh`.

A release script holds the release key of the same commit (data/update-key.pem);
it is refused while that file holds no key. A test script (--test-key) holds a
throwaway public key instead and may read another release folder (https, or
http on this computer); it is for CI and tests and is never released.
"""
import argparse
from pathlib import Path
import re
import sys

import update_manifest

ROOT = Path(__file__).resolve().parent.parent
TEMPLATE = ROOT / 'packaging' / 'linux' / 'install.sh'
KEY = ROOT / 'data' / 'update-key.pem'
ICON = ROOT / 'packaging' / 'linux' / 'fluidcraft.svg'
# The newest release's files; GitHub's latest release skips pre-releases.
RELEASES = f'https://github.com/{update_manifest.REPO}/releases/latest/download'
KEY_MARK = '@UPDATE_KEY@'
ICON_MARK = '@ICON_SVG@'
RELEASES_MARK = '@RELEASES@'
PEM = re.compile(r'-----BEGIN PUBLIC KEY-----\n[A-Za-z0-9+/=\n]+?-----END PUBLIC KEY-----')
# The here-document ends that hold the key and the icon in the script.
ENDS = ('FLUIDCRAFT_KEY', 'FLUIDCRAFT_ICON')
# The release folder: https, or plain http only to this computer (tests), and
# only characters that need no quoting in the script.
RELEASE_URL = re.compile(r'(https://[A-Za-z0-9.-]+(:[0-9]+)?'
                         r'|http://(127\.0\.0\.1|localhost|\[::1\])(:[0-9]+)?)'
                         r'(/[A-Za-z0-9._~/-]*)?')


class ScriptError(Exception):
    """A refusal, with what to do instead."""


def key_block(text):
    """The public key's PEM block in `text`, or '' when there is none yet."""
    blocks = PEM.findall(text.replace('\r\n', '\n'))
    if len(blocks) > 1:
        raise ScriptError('the key file holds more than one public key; keep only the release key')
    if not blocks and 'BEGIN' in text:
        raise ScriptError('the key file has a BEGIN line but no complete public key block')
    return blocks[0] if blocks else ''


def render(template, key_text, icon_text, releases=RELEASES):
    """The install script: `template` with the key block, the icon and the
    release folder put in. A script always holds a key."""
    for mark in (KEY_MARK, ICON_MARK, RELEASES_MARK):
        if template.count(mark) != 1:
            raise ScriptError(f'the template must hold {mark} exactly once')
    icon = icon_text.strip()
    for end in ENDS:
        if end in icon:
            raise ScriptError(f'the icon must not contain {end}')
    key = key_block(key_text)
    if not key:
        raise ScriptError('the key file holds no public key yet. A release install script must '
                          'hold the release key: add its public PEM block to '
                          'data/update-key.pem first (docs/adr/0022)')
    releases = releases.rstrip('/')
    if not RELEASE_URL.fullmatch(releases):
        raise ScriptError(f'{releases} is not an https address (or http on this computer)')
    return (template.replace(KEY_MARK, key).replace(ICON_MARK, icon)
            .replace(RELEASES_MARK, releases))


def check_release_script(script, key_text):
    """Refuses `script` unless it is a release script: it holds the release key
    in `key_text` and reads the newest release on GitHub."""
    key = key_block(key_text)
    if not key:
        raise ScriptError('the key file holds no public key yet; a release needs the release key')
    held = script.split("<<'FLUIDCRAFT_KEY'\n", 1)[-1].split('\nFLUIDCRAFT_KEY\n', 1)[0]
    if held.strip() != key:
        raise ScriptError('install.sh does not hold the release key of data/update-key.pem '
                          '(a test script, or one from another commit)')
    if f'\nRELEASES={RELEASES}\n' not in script:
        raise ScriptError(f'install.sh does not read the newest release at {RELEASES}')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--template', type=Path, default=TEMPLATE)
    parser.add_argument('--key', type=Path, default=KEY, help='public key file (PEM)')
    parser.add_argument('--test-key', type=Path,
                        help='a throwaway public key (PEM): writes a test script, never released')
    parser.add_argument('--release-url', help='test scripts only: the folder holding latest.json')
    parser.add_argument('--icon', type=Path, default=ICON)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args(argv)
    if args.release_url and not args.test_key:
        print('install_script: --release-url is for test scripts only (with --test-key); '
              'a release script reads the newest release on GitHub. Nothing was written.',
              file=sys.stderr)
        return 2
    key = args.test_key or args.key
    try:
        script = render(args.template.read_text(encoding='utf-8'),
                        key.read_text(encoding='utf-8'),
                        args.icon.read_text(encoding='utf-8'),
                        args.release_url or RELEASES)
    except ScriptError as error:
        print(f'install_script: {error}. Nothing was written.', file=sys.stderr)
        return 1
    args.out.write_text(script, encoding='utf-8')
    args.out.chmod(0o755)
    kind = f'a TEST script with the throwaway key {key}' if args.test_key else 'with the release key'
    print(f'{args.out}: written, {kind}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
