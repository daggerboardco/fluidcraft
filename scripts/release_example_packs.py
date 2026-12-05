"""Pack built examples and attach them to an existing GitHub Release (docs/examples.md).

Dry run by default: packs, checks each pack against its pin in
examples/catalogue.json and prints the upload command without running it.
--publish uploads to the release v<version>, which must already exist; this
script never creates releases or tags, and never replaces an uploaded asset.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys

import update_manifest

ROOT = Path(__file__).resolve().parent.parent


def pinned(catalogue):
    data = json.loads(Path(catalogue).read_text())
    return {e['id']: e for e in data['examples']}


def pack(binary, built, out, version):
    subprocess.run([str(binary), 'example', 'pack', str(built), '--out', str(out),
                    '--version', version], check=True, stdout=subprocess.DEVNULL)
    definition = json.loads((Path(built) / 'example.json').read_text())
    manifest = json.loads((Path(out) / f"{definition['id']}-{version}.json").read_text())
    (entry,) = manifest['examples']
    return entry, Path(out) / entry['url'].rsplit('/', 1)[1]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('built', nargs='+', type=Path, help='built example directories')
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/release/fluidcraft')
    parser.add_argument('--version', required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--catalogue', type=Path, default=ROOT / 'examples/catalogue.json')
    parser.add_argument('--repo', default=update_manifest.REPO)
    parser.add_argument('--gh', default='gh')
    parser.add_argument('--publish', action='store_true',
                        help='upload (owner only); the release must already exist')
    args = parser.parse_args(argv)
    pins = pinned(args.catalogue)
    archives = []
    for built in args.built:
        entry, archive = pack(args.binary, built, args.out, args.version)
        pin = pins.get(entry['id'])
        if pin != entry:
            print(f"{entry['id']}: the pack does not match its pin in {args.catalogue}:\n"
                  f"  pinned {json.dumps(pin)}\n  packed {json.dumps(entry)}\n"
                  'Pin it (example pack --catalogue), commit and rebuild the app first.',
                  file=sys.stderr)
            return 1
        print(f"{archive.name}: {entry['size']} bytes, sha256 {entry['sha256']} (matches its pin)")
        archives.append(archive)
    tag = f'v{args.version}'
    upload = [args.gh, 'release', 'upload', tag, *map(str, archives), '--repo', args.repo]
    print('upload command: ' + ' '.join(upload))
    if not args.publish:
        print('dry run: nothing uploaded (pass --publish to upload)')
        return 0
    if subprocess.run([args.gh, 'release', 'view', tag, '--repo', args.repo],
                      stdout=subprocess.DEVNULL).returncode != 0:
        print(f'release {tag} does not exist; create it first (this script never does)',
              file=sys.stderr)
        return 1
    subprocess.run(upload, check=True)
    print(f'uploaded {len(archives)} pack(s) to {tag}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
