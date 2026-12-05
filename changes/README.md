# Changelog fragments

Each pull request adds one file here instead of editing `CHANGELOG.md`, so pull
requests that run in parallel never conflict over it:
`changes/<PR-or-issue number>-<slug>.md`, lower case, e.g. `186-boundary-conditions.md`.
Use the pull request's number once it has one.

A fragment holds [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) sections
(`### Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Security`), or this
project's `### Repository` for changes to the repository and how to contribute rather
than to the app (it is assembled first, as in `CHANGELOG.md`), and their list items
only; continuation lines are indented by two spaces:

```markdown
### Added

- What a user can now do, in the app's own words (#123).

### Fixed

- What no longer goes wrong.
```

`python3 scripts/assemble_changelog.py --check` checks every fragment (CI runs it).
At a release the maintainer runs
`python3 scripts/assemble_changelog.py --version <x.y.z> --date <YYYY-MM-DD> --write`:
the fragments and the entries already under `[Unreleased]` become that version's
section, and the fragments are removed. Without `--version`, `--write` adds them to the
top of `[Unreleased]`; without `--write` it prints the result and changes nothing.
