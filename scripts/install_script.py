"""Write the release's install script, install.sh (docs/adr/0019).

    install_script.py --out dist/install.sh

It is packaging/linux/install.sh with two things put in from the same commit:
the update signing key's public PEM block (data/update-key.pem; nothing while
that file holds no key, and the script then says it didn't check a signature)
and the icon (packaging/linux/fluidcraft.svg). The script needs no other file,
so it can run as `wget -qO- <url> | sh`.
"""
import argparse
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
TEMPLATE = ROOT / 'packaging' / 'linux' / 'install.sh'
KEY = ROOT / 'data' / 'update-key.pem'
ICON = ROOT / 'packaging' / 'linux' / 'fluidcraft.svg'
KEY_MARK = '@UPDATE_KEY@'
ICON_MARK = '@ICON_SVG@'
PEM = re.compile(r'-----BEGIN PUBLIC KEY-----\n[A-Za-z0-9+/=\n]+?-----END PUBLIC KEY-----')
# The here-document ends that hold the key and the icon in the script.
ENDS = ('FLUIDCRAFT_KEY', 'FLUIDCRAFT_ICON')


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


def render(template, key_text, icon_text):
    """The install script: `template` with the key block and the icon put in."""
    for mark in (KEY_MARK, ICON_MARK):
        if template.count(mark) != 1:
            raise ScriptError(f'the template must hold {mark} exactly once')
    icon = icon_text.strip()
    for end in ENDS:
        if end in icon:
            raise ScriptError(f'the icon must not contain {end}')
    return template.replace(KEY_MARK, key_block(key_text)).replace(ICON_MARK, icon)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--template', type=Path, default=TEMPLATE)
    parser.add_argument('--key', type=Path, default=KEY, help='public key file (PEM)')
    parser.add_argument('--icon', type=Path, default=ICON)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        script = render(args.template.read_text(encoding='utf-8'),
                        args.key.read_text(encoding='utf-8'),
                        args.icon.read_text(encoding='utf-8'))
    except ScriptError as error:
        print(f'install_script: {error}', file=sys.stderr)
        return 1
    args.out.write_text(script, encoding='utf-8')
    args.out.chmod(0o755)
    signed = 'with the update key' if key_block(args.key.read_text(encoding='utf-8')) else 'without an update key'
    print(f'{args.out}: written {signed}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
