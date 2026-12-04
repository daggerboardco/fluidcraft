"""A stand-in for `gh` in the release tool tests: serves a fake draft folder.

The state folder (FAKE_GH_STATE) holds:
  release.json    {"tagName", "isDraft", "targetCommitish"}; absent: no release
  assets/         the release's files
  commits/<sha>/  the files of each commit
  settings.json   {"immutable": bool, "tags": [...], "runs": [{"workflow", ...}]}
  calls.log       one line per call, with a test's `fake-` GH_TOKEN (written here)
Only the commands the release tools use are understood; anything else fails loudly.
Error text follows gh 2.106.0 (`release not found`, `gh: Not Found (HTTP 404)`).
"""
import json
import os
from pathlib import Path
import shutil
import sys

STATE = Path(os.environ['FAKE_GH_STATE'])


def option(args, name):
    return args[args.index(name) + 1]


def not_found():
    print('{"message":"Not Found","status":"404"}', end='')
    print('gh: Not Found (HTTP 404)', file=sys.stderr)
    return 1


def release(args):
    path = STATE / 'release.json'
    if not path.exists() or json.loads(path.read_text())['tagName'] != args[0]:
        print('release not found', file=sys.stderr)
        return None
    return json.loads(path.read_text())


def main(args):
    with open(STATE / 'calls.log', 'a') as log:
        # Only a test's own marker token is logged, never a real one.
        marker = os.environ.get('GH_TOKEN', '')
        marker = f'[gh-auth {marker}] ' if marker.startswith('fake-') else ''
        log.write(marker + ' '.join(args) + '\n')
    settings = json.loads((STATE / 'settings.json').read_text())
    assets = STATE / 'assets'
    if args[:2] == ['release', 'view']:
        data = release(args[2:])
        if data is None:
            return 1
        data['assets'] = [{'name': p.name, 'size': p.stat().st_size}
                          for p in sorted(assets.iterdir())]
        print(json.dumps(data))
        return 0
    if args[:2] == ['release', 'download']:
        if release(args[2:]) is None:
            return 1
        for p in assets.iterdir():
            shutil.copy(p, Path(option(args, '--dir')) / p.name)
        return 0
    if args[:2] == ['release', 'upload']:
        if release(args[2:]) is None:
            return 1
        files = [Path(a) for a in args[3:args.index('--repo')]]
        for f in files:
            if (assets / f.name).exists():
                print(f'asset under the same name already exists: [{f.name}]', file=sys.stderr)
                return 1
        for f in files:
            shutil.copy(f, assets / f.name)
        return 0
    if args[0] == 'api':
        path = args[-1]
        rest = '/'.join(path.removeprefix('repos/').split('/')[2:])
        if rest.startswith('contents/'):
            file, _, ref = rest.removeprefix('contents/').partition('?ref=')
            target = STATE / 'commits' / ref / file
            if not target.is_file():
                return not_found()
            sys.stdout.buffer.write(target.read_bytes())
            return 0
        if rest == 'immutable-releases':
            if not settings.get('immutable'):
                return not_found()
            print(json.dumps({'enabled': True, 'enforced_by_owner': False}))
            return 0
        if rest.startswith('git/ref/tags/'):
            if rest.removeprefix('git/ref/tags/') not in settings.get('tags', []):
                return not_found()
            print('{"ref": "refs/tags/%s"}' % rest.removeprefix('git/ref/tags/'))
            return 0
    if args[:2] == ['run', 'list']:
        workflow, commit = option(args, '--workflow'), option(args, '--commit')
        print(json.dumps([{k: v for k, v in r.items() if k != 'workflow'}
                          for r in settings.get('runs', [])
                          if r['workflow'] == workflow and r['headSha'] == commit]))
        return 0
    print(f'fake gh does not know: {args}', file=sys.stderr)
    return 3


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
