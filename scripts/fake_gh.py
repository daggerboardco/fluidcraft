"""A stand-in for `gh` in the release tool tests: serves a fake draft folder.

The state folder (FAKE_GH_STATE) holds:
  release.json    {"tagName", "isDraft", "targetCommitish"}; absent: no release
  assets/         the release's files
  commits/<sha>/  the files of each commit
  settings.json   {"immutable": bool, "tags": [...], "runs": [{"workflow", ...}],
                   "fail_upload": name}  (`release create` stops at that file, as an
                   upload that fails part way does, leaving the draft behind),
                   "lose_upload": name  (`release create` succeeds without that file),
                   "ignore_draft": true  (`release create` publishes even with --draft),
                   "fail_delete": true}  (`release delete` fails)
                  Each run may also have "headBranch"; `run list` filters on
                  --event, --branch and --status (a conclusion, as GitHub's own
                  status filter takes one) and keeps the settings' order (newest first).
                  "fail_issues": true makes every `issue` command fail.
  issues.json     [{"number", "title", "state" (OPEN or CLOSED), "body", "comments",
                   "labels"}]; `issue create --label` and `issue edit --add-label`
                  add labels;
                  `issue list --search` finds every title holding the quoted words,
                  as GitHub's search does, not only the exact title
  notes.md        the notes `release create` was given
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


def every(args, name):
    """The values of an option given any number of times."""
    return [args[i + 1] for i, a in enumerate(args[:-1]) if a == name]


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


def create(args, settings, assets):
    """`release create TAG FILE... --repo R --draft --target SHA --title T --notes-file N`."""
    tag = args[0]
    if (STATE / 'release.json').exists():
        print('HTTP 422: Validation Failed (https://api.github.com/repos/R/releases)\n'
              'Release.tag_name already exists', file=sys.stderr)
        return 1
    files = [Path(a) for a in args[1:args.index('--repo')]]
    (STATE / 'release.json').write_text(json.dumps({
        'tagName': tag, 'isDraft': '--draft' in args and not settings.get('ignore_draft'),
        'targetCommitish': option(args, '--target'), 'name': option(args, '--title')}))
    shutil.copy(option(args, '--notes-file'), STATE / 'notes.md')
    assets.mkdir(exist_ok=True)
    for f in files:
        if f.name == settings.get('fail_upload'):
            print(f'HTTP 502: upload of {f.name} failed', file=sys.stderr)
            return 1
        if f.name != settings.get('lose_upload'):
            shutil.copy(f, assets / f.name)
    print(f'https://github.com/R/releases/tag/untagged-{tag}')
    return 0


def issue(args, settings):
    """`issue list|create|reopen|comment|edit ... --repo R`."""
    if settings.get('fail_issues'):
        print('HTTP 502: Bad Gateway', file=sys.stderr)
        return 1
    path = STATE / 'issues.json'
    issues = json.loads(path.read_text()) if path.exists() else []
    command = args[0]
    if command == 'list':
        state = option(args, '--state')
        words = option(args, '--search').split('"')[1].lower().split()
        fields = option(args, '--json').split(',')
        found = [i for i in issues
                 if all(w in i['title'].lower().split() for w in words)
                 and state in ('all', i['state'].lower())]
        print(json.dumps([{k: v for k, v in dict(i, url=url(i)).items() if k in fields}
                          for i in found[:int(option(args, '--limit'))]]))
        return 0
    if command == 'create':
        new = {'number': max([i['number'] for i in issues], default=0) + 1,
               'title': option(args, '--title'), 'state': 'OPEN',
               'body': Path(option(args, '--body-file')).read_text(), 'comments': [],
               'labels': every(args, '--label')}
        issues.append(new)
        path.write_text(json.dumps(issues))
        print(url(new))
        return 0
    found = [i for i in issues if str(i['number']) == args[1]]
    if not found:
        print(f'GraphQL: Could not resolve to an issue or pull request with the number of '
              f'{args[1]}. (repository.issue)', file=sys.stderr)
        return 1
    if command == 'reopen':
        found[0]['state'] = 'OPEN'
    elif command == 'edit' and '--add-label' in args:
        labels = found[0].setdefault('labels', [])
        labels += [label for label in every(args, '--add-label') if label not in labels]
    elif command == 'comment':
        found[0]['comments'].append(Path(option(args, '--body-file')).read_text())
        print(f'{url(found[0])}#issuecomment-{len(found[0]["comments"])}')
    else:
        print(f'fake gh does not know: issue {args}', file=sys.stderr)
        return 3
    path.write_text(json.dumps(issues))
    return 0


def url(issue):
    return f'https://github.com/R/issues/{issue["number"]}'


def main(args):
    with open(STATE / 'calls.log', 'a') as log:
        # Only a test's own marker token is logged, never a real one.
        marker = os.environ.get('GH_TOKEN', '')
        marker = f'[gh-auth {marker}] ' if marker.startswith('fake-') else ''
        log.write(marker + ' '.join(args) + '\n')
    settings = json.loads((STATE / 'settings.json').read_text())
    if args[0] == 'issue':
        return issue(args[1:], settings)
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
    if args[:2] == ['release', 'create']:
        return create(args[2:], settings, assets)
    if args[:2] == ['release', 'delete']:
        if release(args[2:]) is None or '--yes' not in args or '--cleanup-tag' in args:
            return 1
        if settings.get('fail_delete'):
            print('HTTP 502: Bad Gateway', file=sys.stderr)
            return 1
        (STATE / 'release.json').unlink()
        for p in assets.iterdir():
            p.unlink()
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
        workflow = option(args, '--workflow')
        commit = option(args, '--commit') if '--commit' in args else None
        fields = option(args, '--json').split(',')
        wanted = {key: option(args, flag) for key, flag in (
            ('event', '--event'), ('headBranch', '--branch'), ('conclusion', '--status'))
            if flag in args}
        runs = [r for r in settings.get('runs', [])
                if r['workflow'] == workflow and commit in (None, r['headSha'])
                and all(r.get(k) == v for k, v in wanted.items())]
        print(json.dumps([{k: v for k, v in r.items() if k in fields}
                          for r in runs[:int(option(args, '--limit'))]]))
        return 0
    print(f'fake gh does not know: {args}', file=sys.stderr)
    return 3


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
