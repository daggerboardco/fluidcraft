"""Check and sign the draft release v<version> on the maintainer's machine
(docs/adr/0022, step 3).

    sign_release.py --version 0.1.0 --key release-key.pem --binary target/release/fluidcraft BUILT...

BUILT are the built example folders (docs/examples.md); --binary is the `fluidcraft`
program built from the release commit, which packs them. The script downloads the
draft's files and stops at the first problem; then nothing is signed or uploaded:

1. the draft holds latest.json, the files it lists and nothing else (example packs
   may already be attached), and no latest.json.sig yet;
2. each file's SHA-256 and size match latest.json;
3. the version in latest.json matches the tag and the release commit's Cargo.toml;
4. the notes in latest.json match that version's CHANGELOG section;
5. the example packs, packed again (scripts/release_example_packs.py), match the pins
   in the release commit's examples/catalogue.json, and so do any already attached;
6. latest.json is signed with ML-DSA-87 through OpenSSL 3.5 or newer (OpenSSL asks
   for the key's password), and the signature is checked against data/update-key.pem
   of the release commit.

Only then does it upload the example packs that aren't attached yet (with
release_example_packs.py --publish) and latest.json.sig. It never replaces an
attached file, never creates a release or tag and never publishes. The release
commit is the commit the draft was created for. Needs Python 3.11 or newer and `gh`
logged in with push access. Next: the pre-publish check.
"""
import argparse
import contextlib
import io
import json
from pathlib import Path
import subprocess
import sys

import release_draft as rd
import release_example_packs
import update_manifest


def built_id(folder):
    try:
        return json.loads((Path(folder) / 'example.json').read_text())['id']
    except (OSError, json.JSONDecodeError, KeyError) as e:
        raise rd.ReleaseError(f'{folder} is not a built example ({e})')


def packs_script(args, out):
    """Runs release_example_packs.py; its output goes to `out`. Exit code."""
    try:
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            return release_example_packs.main(args)
    except (OSError, subprocess.CalledProcessError, json.JSONDecodeError, KeyError,
            ValueError) as e:
        print(f'packing failed: {e}', file=out)
        return 1


def sign(github, version, key, built, binary, openssl_bin='openssl', out=None):
    """True when the draft was signed and uploaded; False when it stopped."""
    out = out or sys.stdout
    uploaded = False

    def ok(text):
        print(f'OK    {text}', file=out)

    try:
        with rd.work_folder() as work:
            work = Path(work)
            if not update_manifest.supports_ml_dsa(openssl_bin):
                raise rd.ReleaseError(f'`{openssl_bin}` cannot sign with ML-DSA-87; use '
                                      'OpenSSL 3.5 or newer')
            draft = rd.draft(github, version)
            ok(f'{draft.tag} is a draft for commit {draft.commit}')
            commit = rd.Commit(github, draft.commit)
            pinned = rd.pins(commit.catalogue(), version)
            if rd.SIGNATURE in draft.assets:
                raise rd.ReleaseError(f'the draft already has {rd.SIGNATURE}; it was signed '
                                      'before (the pre-publish check comes next)')
            files = work / 'draft'
            files.mkdir()
            github.download(draft.tag, files)
            manifest = rd.read_manifest(files / rd.MANIFEST)
            listed = set(rd.download_names(manifest)) | {rd.MANIFEST}
            extra = sorted(set(draft.assets) - listed - set(pinned))
            if extra:
                raise rd.ReleaseError('the draft has files that latest.json does not list: '
                                      + ', '.join(extra))
            ok(rd.check_downloads(manifest, files, version))
            ok(rd.check_version(manifest, version, commit.version()))
            ok(rd.check_notes(manifest, commit.changelog(), version))

            by_id = {}
            for folder in built:
                by_id.setdefault(built_id(folder), folder)
            wanted = {pin['id'] for pin in pinned.values()}
            if set(by_id) != wanted or len(by_id) != len(built):
                raise rd.ReleaseError(
                    'give each example pack of this release exactly once: the catalogue pins '
                    f'{", ".join(sorted(wanted)) or "none"}; given '
                    f'{", ".join(built_id(b) for b in built) or "none"}')
            attached = {name: pin for name, pin in pinned.items() if name in draft.assets}
            for name, pin in sorted(attached.items()):
                rd.check_pack(files / name, pin)
                ok(f'{name} is already attached and matches its pin')
            to_upload = [by_id[pin['id']] for name, pin in sorted(pinned.items())
                         if name not in attached]
            catalogue = work / 'catalogue.json'
            catalogue.write_text(commit.catalogue())
            pack_args = [*map(str, to_upload), '--binary', str(binary), '--version', version,
                         '--out', str(work / 'packs'), '--catalogue', str(catalogue),
                         '--repo', github.repo, '--gh', github.gh]
            (work / 'packs').mkdir()
            if to_upload:
                report = io.StringIO()
                if packs_script(pack_args, report) != 0:
                    raise rd.ReleaseError('an example pack, packed again, does not match its '
                                          'pin:\n' + report.getvalue().strip())
                ok(f'{len(to_upload)} example pack(s), packed again, match the catalogue')

            public = commit.public_key(work)
            signature = update_manifest.sign(files / rd.MANIFEST, key, openssl_bin)
            if not update_manifest.verify(files / rd.MANIFEST, signature, public, openssl_bin):
                signature.unlink()
                raise rd.ReleaseError(f'the signature does not check out against '
                                      f'{rd.PUBLIC_KEY} of the release commit: is this the '
                                      'release key?')
            ok(f'latest.json is signed and checks out against {rd.PUBLIC_KEY} of the '
               'release commit')

            if to_upload:
                report = io.StringIO()
                uploaded = True
                if packs_script([*pack_args, '--publish'], report) != 0:
                    raise rd.ReleaseError('uploading the example packs failed:\n'
                                          + report.getvalue().strip())
                ok(f'uploaded {len(to_upload)} example pack(s)')
            uploaded = True
            github.upload(draft.tag, [signature])
            ok(f'uploaded {rd.SIGNATURE}')
    except (rd.ReleaseError, update_manifest.ManifestError) as e:
        print(f'STOP  {e}', file=out)
        print('Some files may have been uploaded; nothing was replaced. Check the draft.'
              if uploaded else 'Nothing was signed or uploaded.', file=out)
        return False
    print(f'Signed {rd.tag(version)}. Next: run the pre-publish check '
          f'(scripts/check_release.py --version {version}).', file=out)
    return True


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('built', nargs='*', type=Path, help='built example folders')
    parser.add_argument('--version', required=True, help='the version, like 0.1.0')
    parser.add_argument('--key', required=True, type=Path, help='the ML-DSA-87 signing key')
    parser.add_argument('--binary', type=Path, default=rd.update_manifest.ROOT
                        / 'target/release/fluidcraft', help='fluidcraft built from the '
                        'release commit')
    parser.add_argument('--repo', default=rd.REPO)
    parser.add_argument('--gh', default='gh')
    parser.add_argument('--openssl', default='openssl')
    args = parser.parse_args(argv)
    return 0 if sign(rd.GitHub(args.gh, args.repo), args.version, args.key, args.built,
                     args.binary, args.openssl) else 1


if __name__ == '__main__':
    sys.exit(main())
