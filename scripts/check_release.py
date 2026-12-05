"""The pre-publish check: reads the draft release v<version> and passes only when it can
be published (docs/adr/0022, step 4).

    check_release.py --version 0.1.0

It prints each condition with PASS or FAIL and exits 0 only when every one passes:

- the draft has exactly the expected files: each download that latest.json lists,
  latest.json, latest.json.sig and the release's example packs;
- each download matches the signed latest.json, which names this version;
- latest.json.sig checks out against data/update-key.pem of the release commit;
- the example packs match the pins in examples/catalogue.json of the release commit;
- the install test passed on the release commit: a run of the install test workflow
  on it, or the release workflow's run for it (which runs the install test), started
  by hand on main;
- immutable releases are on;
- the tag v<version> doesn't exist yet.

The release commit is the commit the draft was created for. The check only reads: it
never uploads, signs or publishes. It needs `gh` logged in with access to the draft
(push access, which drafts need) and to the repository's settings; in CI, set
RELEASE_SETTINGS_TOKEN to a token with Administration read for the immutable releases
check. OpenSSL 3.5 or newer checks the signature.
"""
import argparse
import sys

import release_draft as rd

CONDITIONS = (
    'exactly the expected files are attached',
    'each download matches the signed latest.json',
    'latest.json.sig checks out against the release commit\'s public key',
    'the example packs match the catalogue',
    'the install test passed on this exact commit',
    'immutable releases are on',
    'the tag does not exist yet',
)


def run(github, version, openssl_bin='openssl', out=None):
    """Prints every condition with its result; True when all pass."""
    out = out or sys.stdout
    results = []
    with rd.work_folder() as work:
        state = {}

        def draft():
            state['draft'] = rd.draft(github, version)
            github.download(state['draft'].tag, work)
            state['manifest'] = rd.read_manifest(f'{work}/{rd.MANIFEST}')
            commit = rd.Commit(github, state['draft'].commit)
            state['commit'] = commit
            state['pins'] = rd.pins(commit.catalogue(), version)
            return f'{state["draft"].tag} is a draft for commit {state["draft"].commit}'

        def files():
            return rd.check_exact_files(state['draft'].assets, state['manifest'], state['pins'])

        def downloads():
            if state['manifest'].get('version') != version:
                raise rd.ReleaseError(f'{rd.MANIFEST} says version '
                                      f'{state["manifest"].get("version")}, not {version}')
            return rd.check_downloads(state['manifest'], work, version)

        def signature():
            return rd.check_signature(work, state['commit'].public_key(work), openssl_bin)

        def packs():
            return rd.check_packs(work, state['pins'])

        def install_test():
            commit = state['draft'].commit
            return rd.check_install_test(github, commit)

        def immutable():
            if not github.immutable_releases():
                raise rd.ReleaseError('immutable releases are off (or this token cannot read '
                                      'the setting: it needs Administration read)')
            return 'GitHub reports the setting enabled'

        def no_tag():
            if github.tag_exists(rd.tag(version)):
                raise rd.ReleaseError(f'the tag {rd.tag(version)} already exists')
            return f'there is no tag {rd.tag(version)}'

        # The first check reads the draft; the next five need what it read.
        checks = [('the draft release can be read', draft, False),
                  *((c, f, f not in (immutable, no_tag)) for c, f in zip(
                      CONDITIONS, (files, downloads, signature, packs, install_test,
                                   immutable, no_tag)))]
        for condition, check, needs_draft in checks:
            if needs_draft and not results[0]:
                detail, ok = 'not checked: the draft could not be read', False
            else:
                try:
                    detail, ok = check(), True
                except rd.ReleaseError as e:
                    detail, ok = str(e), False
            results.append(ok)
            print(f'{"PASS" if ok else "FAIL"}  {condition}: {detail}', file=out)
    passed = all(results)
    print('All conditions pass: the draft can be published.' if passed else
          'Do not publish: fix what failed and run this check again.', file=out)
    return passed


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--version', required=True, help='the version, like 0.1.0')
    parser.add_argument('--repo', default=rd.REPO)
    parser.add_argument('--gh', default='gh')
    parser.add_argument('--openssl', default='openssl')
    args = parser.parse_args(argv)
    try:
        rd.update_manifest.check_version(args.version)
    except rd.update_manifest.ManifestError as e:
        print(f'refused: {e}', file=sys.stderr)
        return 2
    return 0 if run(rd.GitHub(args.gh, args.repo), args.version, args.openssl) else 1


if __name__ == '__main__':
    sys.exit(main())
