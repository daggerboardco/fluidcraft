"""The release workflow's steps (.github/workflows/release.yml, docs/adr/0022 step 2).

    release_workflow.py check --commit SHA [--root .]
    release_workflow.py files --dist dist --version V --out draft --aur aur
    release_workflow.py draft --version V --commit SHA --files draft

`check` runs first, on the checked-out release commit: the commit is given as its
full SHA, its Cargo.toml version is a release version (no pre-release part) with a
section in CHANGELOG.md, data/update-key.pem holds the release key (a release's
install.sh must hold it), and neither the tag v<version> nor a release of that name
exists yet. It writes `version` and `tag` to GITHUB_OUTPUT.

`files` takes the built release files (packaging/linux/build.sh's dist/), checks
them against their SHA256SUMS, checks that install.sh is a release script (the
release commit's key, GitHub's latest release), and writes the draft's files into --out: the
downloads (the AppImage, the binary archive and install.sh) and an unsigned
latest.json listing them, with that version's CHANGELOG section as its notes and
the section's date (today's when the heading has none). The `fluidcraft-bin`
PKGBUILD and .SRCINFO go to --aur: they are kept as a workflow artifact for the
owner's AUR push, not attached, because every attached file other than latest.json
and the packs must be listed in latest.json (the pre-publish check).

`draft` runs only after every test passed. It creates the DRAFT release v<version>
for the release commit's full SHA with exactly the files in --files (latest.json and
the downloads it lists, which must match it), then reads the draft back. If creating
it fails part way, it deletes that incomplete draft, so nothing is left. It never
signs, never publishes and never creates a tag: a draft has no tag until the owner
publishes it. The draft's notes are latest.json's: that version's CHANGELOG section.

Every GitHub call goes through release_draft.GitHub (`gh`).
"""
import argparse
import datetime
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib

import aur_package
import install_script
import release_draft as rd
import update_manifest

ROOT = Path(__file__).resolve().parent.parent
SUMS = 'SHA256SUMS'


class Refused(Exception):
    """A step that can't go on, in a sentence that says why."""


def downloads(version):
    return [name.format(version=version) for name in rd.RELEASE_FILES]


def full_sha(commit):
    if not rd.COMMIT.match(commit):
        raise Refused(f'`{commit}` is not a commit: give the full 40-character SHA of the '
                      'release commit (lower case), never a branch, a tag or a short SHA')
    return commit


def release_version(root):
    try:
        version = tomllib.loads((Path(root) / 'Cargo.toml').read_text())['package']['version']
    except (OSError, tomllib.TOMLDecodeError, KeyError) as e:
        raise Refused(f'Cargo.toml has no package version ({e})')
    try:
        update_manifest.check_version(version)
    except update_manifest.ManifestError as e:
        raise Refused(str(e))
    if '-' in version:
        raise Refused(f'{version} is a pre-release version; the update button never offers '
                      'one and fluidcraft-bin can\'t package one, so it is not released')
    return version


def notes(root, version):
    try:
        return update_manifest.changelog_section(
            (Path(root) / 'CHANGELOG.md').read_text(encoding='utf-8'), version)
    except (OSError, update_manifest.ManifestError) as e:
        raise Refused(str(e))


def release_date(root, version):
    """The date in the CHANGELOG heading `## [version] - YYYY-MM-DD`, else today (UTC)."""
    text = (Path(root) / 'CHANGELOG.md').read_text(encoding='utf-8')
    heading = re.search(rf'^## \[{re.escape(version)}\][ \t]+-[ \t]+(\d{{4}}-\d{{2}}-\d{{2}})\s*$',
                        text, re.M)
    if heading:
        return heading.group(1)
    return datetime.datetime.now(datetime.timezone.utc).date().isoformat()


def no_release_yet(github, version):
    tag = rd.tag(version)
    if github.tag_exists(tag):
        raise Refused(f'the tag {tag} already exists: that version is released; a fix '
                      'ships as the next version')
    if github.release(tag) is not None:
        raise Refused(f'a release {tag} already exists (perhaps a draft of an earlier run); '
                      'delete that draft first if it is not wanted, then run this again')


def release_key(root):
    """The release commit's public key block; refuses when there is none yet."""
    path = Path(root) / install_script.KEY.relative_to(install_script.ROOT)
    try:
        key = install_script.key_block(path.read_text(encoding='utf-8'))
    except (OSError, install_script.ScriptError) as e:
        raise Refused(f'data/update-key.pem: {e}')
    if not key:
        raise Refused('data/update-key.pem holds no release key yet: add the release key\'s '
                      'public PEM block by pull request first (docs/adr/0022), so the '
                      'release\'s install.sh can check what it installs')
    return path.read_text(encoding='utf-8')


def check(args, github, say):
    commit = full_sha(args.commit)
    head = subprocess.run(['git', '-C', str(args.root), 'rev-parse', 'HEAD'],
                          capture_output=True, text=True)
    if head.returncode != 0 or head.stdout.strip() != commit:
        raise Refused(f'the checked-out commit is not {commit} '
                      f'({head.stdout.strip() or head.stderr.strip()})')
    version = release_version(args.root)
    say(f'OK  the release commit {commit} says version {version}')
    notes(args.root, version)
    say(f'OK  CHANGELOG.md has a section [{version}]')
    release_key(args.root)
    say('OK  data/update-key.pem holds the release key')
    no_release_yet(github, version)
    say(f'OK  there is no tag {rd.tag(version)}')
    say(f'OK  there is no release {rd.tag(version)}')
    if args.github_output:
        with open(args.github_output, 'a') as out:
            out.write(f'version={version}\ntag={rd.tag(version)}\n')


def check_dist(dist, version):
    """The built files are exactly the downloads and SHA256SUMS, and match it."""
    expected = set(downloads(version)) | {SUMS}
    present = {p.name for p in Path(dist).iterdir()} if Path(dist).is_dir() else set()
    missing, extra = sorted(expected - present), sorted(present - expected)
    if missing or extra:
        parts = (['missing ' + ', '.join(missing)] if missing else []) + \
                (['not expected ' + ', '.join(extra)] if extra else [])
        raise Refused(f'the built files in {dist} differ: ' + '; '.join(parts))
    for name in downloads(version):
        try:
            listed = aur_package.listed_sha256(Path(dist) / SUMS, name)
        except aur_package.Refused as e:
            raise Refused(str(e))
        if update_manifest.digest(Path(dist) / name)[0] != listed:
            raise Refused(f'{name} does not match SHA256SUMS')


def files(args, github, say):
    version = args.version
    update_manifest.check_version(version)
    check_dist(args.dist, version)
    try:
        install_script.check_release_script(
            (Path(args.dist) / 'install.sh').read_text(encoding='utf-8'), release_key(args.root))
    except install_script.ScriptError as e:
        raise Refused(str(e))
    text = notes(args.root, version)
    date = release_date(args.root, version)
    names = downloads(version)
    data = update_manifest.manifest(version, date, text, [Path(args.dist) / n for n in names],
                                    rd.download_base(version))
    try:
        pkgbuild, srcinfo = aur_package.render(aur_package.fields(args.dist))
    except aur_package.Refused as e:
        raise Refused(str(e))
    out = Path(args.out)
    if out.exists():
        raise Refused(f'{out} exists; give a new folder')
    out.mkdir(parents=True)
    for name in names:
        shutil.copyfile(Path(args.dist) / name, out / name)
    (out / rd.MANIFEST).write_text(json.dumps(data, indent=2, ensure_ascii=False) + '\n',
                                   encoding='utf-8')
    aur = Path(args.aur)
    aur.mkdir(parents=True, exist_ok=True)
    (aur / 'PKGBUILD').write_text(pkgbuild)
    (aur / '.SRCINFO').write_text(srcinfo)
    say(f'OK  {rd.MANIFEST} (unsigned): version {version}, date {date}, '
        f'{len(names)} downloads: {", ".join(names)}')
    say(f'OK  fluidcraft-bin PKGBUILD and .SRCINFO in {aur}')


def draft(args, github, say):
    version, commit = args.version, full_sha(args.commit)
    update_manifest.check_version(version)
    folder = Path(args.files)
    try:
        manifest = rd.read_manifest(folder / rd.MANIFEST)
        if manifest.get('version') != version:
            raise Refused(f'{rd.MANIFEST} says version {manifest.get("version")}, not {version}')
        rd.check_downloads(manifest, folder, version)
    except rd.ReleaseError as e:
        raise Refused(str(e))
    expected = sorted(rd.download_names(manifest) + [rd.MANIFEST])
    extra = sorted({p.name for p in folder.iterdir()} - set(expected))
    if extra:
        raise Refused(f'files not listed in {rd.MANIFEST}: {", ".join(extra)}; only '
                      f'{rd.MANIFEST} and its downloads are attached (and never a signature)')
    no_release_yet(github, version)
    say(f'OK  {len(expected)} files match {rd.MANIFEST}; there is no tag or release '
        f'{rd.tag(version)} yet')
    tag = rd.tag(version)
    try:
        with rd.work_folder() as work:
            notes_file = Path(work) / 'notes.md'
            notes_file.write_text(manifest['notes'] + '\n', encoding='utf-8')
            github.create_draft(tag, commit, f'Fluidcraft {version}', notes_file,
                                [folder / n for n in expected])
        made = github.release(tag)
        if made is None:
            raise rd.ReleaseError(f'the draft {tag} can not be read back')
        assets = sorted(a['name'] for a in made.get('assets', []))
        if not made.get('isDraft') or made.get('targetCommitish') != commit or assets != expected:
            raise rd.ReleaseError(
                f'the draft {tag} reads back as draft={made.get("isDraft")}, commit '
                f'{made.get("targetCommitish")}, files {", ".join(assets) or "none"}')
    except rd.ReleaseError as e:
        raise Refused(f'{e}. {remove_incomplete(github, tag, commit)}')
    say(f'OK  the draft {tag} is for {commit} and has {len(assets)} files: {", ".join(assets)}')
    say('Not signed and not published: the owner signs it with scripts/sign_release.py, '
        'then runs the pre-publish check (docs/adr/0022).')


def remove_incomplete(github, tag, commit):
    """Deletes the draft this run created and couldn't finish; says what happened."""
    try:
        left = github.release(tag)
        if left is None:
            return 'No draft was left.'
        if not left.get('isDraft') or left.get('targetCommitish') != commit:
            return (f'The release {tag} found now is not this run\'s draft; it was left '
                    'alone: check it by hand.')
        github.delete_draft(tag)
        return f'The incomplete draft {tag} was deleted.'
    except rd.ReleaseError as e:
        raise Refused(f'creating the draft failed, and so did deleting it again ({e}): '
                      f'delete the draft {tag} by hand')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--repo', default=os.environ.get('GITHUB_REPOSITORY') or rd.REPO)
    parser.add_argument('--gh', default='gh')
    steps = parser.add_subparsers(dest='step', required=True)
    p = steps.add_parser('check', help='check the release commit before anything is built')
    p.add_argument('--commit', required=True, help='full SHA of the release commit')
    p.add_argument('--root', default=str(ROOT), help='its checkout (default: this one)')
    p.add_argument('--github-output', default=os.environ.get('GITHUB_OUTPUT'))
    p = steps.add_parser('files', help="write the draft's files and fluidcraft-bin's recipe")
    p.add_argument('--dist', required=True, help='the built release files')
    p.add_argument('--version', required=True)
    p.add_argument('--root', default=str(ROOT), help='the release commit (its CHANGELOG.md)')
    p.add_argument('--out', required=True, help="a new folder for the draft's files")
    p.add_argument('--aur', required=True, help='a folder for PKGBUILD and .SRCINFO')
    p = steps.add_parser('draft', help='create the draft release')
    p.add_argument('--version', required=True)
    p.add_argument('--commit', required=True, help='full SHA of the release commit')
    p.add_argument('--files', required=True, help="the draft's files (from `files`)")
    # Accept the global options after the step too.
    for sub in steps.choices.values():
        sub.add_argument('--repo', default=argparse.SUPPRESS)
        sub.add_argument('--gh', default=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    github = rd.GitHub(args.gh, args.repo)
    step = {'check': check, 'files': files, 'draft': draft}[args.step]
    try:
        step(args, github, print)
    except (Refused, rd.ReleaseError, update_manifest.ManifestError) as e:
        print(f'STOP  {e}', file=sys.stderr)
        print({'check': 'Nothing was built or created.', 'files': 'Nothing was written.',
               'draft': 'Nothing was created.'}[args.step], file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
