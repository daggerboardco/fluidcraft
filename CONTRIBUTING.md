# Contributing to Fluidcraft

## Contribution license

Fluidcraft uses Apache-2.0 only for its own code and documentation; see [LICENSE](LICENSE).
Unless explicitly stated otherwise, contributions intentionally submitted for inclusion
are under Apache-2.0, as described in section 5 of that license. Submit only work you
have authority to contribute. Identify third-party material and preserve its licenses
and notices; dependency license alternatives do not dual-license Fluidcraft.

Humans and agents meet identical review and evidence standards. Read [the roadmap](roadmap.md)
and [AGENTS.md](AGENTS.md) before work.

## Architecture

```text
Native workspace (primary frontend) ─┐
                                    ├─ Shared Rust engine ─ OpenFOAM mesh/solve
Companion CLI (automation/headless) ─┘                    └─ STEP converter
```

OpenFOAM is treated as a command-line library: Fluidcraft writes the case files and runs
the OpenFOAM tools (`blockMesh`, `snappyHexMesh`, the solvers, `decomposePar`) as
subprocesses, with no FFI. STEP models are converted by the `solidcraft-cli` binary, also
run as a subprocess. The native workspace and the CLI share one engine (the library).
GPU qualification is a separate performance track, not a first-release prerequisite
([performance scope](roadmap.md#gui-examples-and-performance)).

## Project layout

```
fluidcraft/
├── Cargo.toml          # Rust crate
├── roadmap.md          # Approved milestones and acceptance scope
├── CONTEXT.md          # Domain glossary
├── CHANGELOG.md        # Release history; changes/ holds the fragments
├── LICENSE             # Apache-2.0 (Fluidcraft's own code)
├── licensing.md        # Licensing and copyright-compliance rules
├── LICENSES/           # Dependency licence matrix (incl. solidcore/solidcraft)
├── src/
│   ├── lib.rs          # Shared engine
│   ├── main.rs         # Companion CLI entry point
│   ├── cli.rs          # clap CLI: check, setup-solver, new, mesh, solve, …
│   ├── of.rs, of/      # OpenFOAM subprocess orchestration
│   ├── bin/gui.rs      # Native workspace (the app)
│   └── bin/gui/        # Its modules, GUI tests and screenshot scenes
├── data/               # Fluid library, signing keys and other built-in data
├── templates/          # Built-in study templates
├── examples/           # Example cases (the pipe flow), their catalogue, cargo examples
├── docs/               # User and design documentation, ADRs, README pictures
├── packaging/          # AppImage, install script and AUR packages
├── scripts/            # Release, privacy and changelog tooling
├── tests/              # Integration tests and fixtures
└── .github/            # CI, issue and pull request templates
```

## Claim and coordinate

1. Inspect issues, draft PRs, branch state and existing changes. GitHub Issues owns status;
   the roadmap is an index, not a second task tracker.
2. Agree a bounded issue: outcome, exclusions, acceptance evidence, dependencies and files.
   Start only when prerequisite contracts are accepted. Dependent work stays sequential;
   independent non-overlapping work may run in parallel.
3. Record one accountable owner and one linked draft PR per task. Resolve overlapping
   claims before editing. Record blockers and handoffs; release claims explicitly.
   No claim bot or automatic expiry is implied.
4. Preserve others' work and keep one topic per PR. Obtain repository-owner approval for
   scope, supported physics, numerical thresholds and release-policy changes. Readiness
   does not authorize publication or release of private work.

## Implement and verify

Use Rust application orchestration and OpenFOAM subprocesses for initial CPU meshing and
solving. Follow conventions and add regression tests. Read [licensing.md](licensing.md)
for exact-version terms and packaging; update [dependency records](LICENSES/DEPENDENCIES.md)
as appropriate. Other projects' CAD-specific restrictions do not transfer here.

Install Rust and the supported OpenFOAM environment for real-tool tests; record versions.
Tests that run OpenFOAM take the machine's OpenFOAM lock first (`tests/common/openfoam_lock.rs`):
an exclusive lock on the file `FLUIDCRAFT_OPENFOAM_LOCK` names, by default
`/tmp/fluidcraft-openfoam.lock` on Unix (fixed, not under `TMPDIR`, so every shell on the
machine shares it; elsewhere, one in the temporary folder), so two runs never overlap; a
test waits, saying so, while another holds it. Set `FLUIDCRAFT_OPENFOAM_LOCK` to use
another file (every run that should share the lock must name the same one). Wrap
OpenFOAM commands run by hand in the same lock with
`flock "${FLUIDCRAFT_OPENFOAM_LOCK:-/tmp/fluidcraft-openfoam.lock}" <command>`. A new OpenFOAM test takes it as its first
statement; `tests/openfoam_lock.rs` checks that.
Run existing CI checks and the privacy guard:

~~~sh
python3 scripts/check_all.py            # every CI check, in CI's order; --quick skips the release build
~~~

or run them by hand:

~~~sh
cargo build --release
cargo test
cargo clippy -- -D warnings
cargo fmt -- --check
python3 -m unittest discover -s scripts -p 'test_*.py'
python3 scripts/check_privacy.py --base <base-commit>
python3 scripts/check_glossary.py
~~~

`scripts/check_glossary.py` reports words [CONTEXT.md](CONTEXT.md) lists under _Avoid_
in the GUI's strings and the changelog fragments, with the glossary term to use (its
rules are at the top of the script); `--base <base-commit>` shows only your added lines.
Wording already on `main` is listed in `scripts/glossary_allow.txt`: reword it and
remove its line, never add one for new wording.

Run the checks at the exact commit you are about to push, after your last file is
written: a check run before the final commit cannot see what that commit added.

CI has no STEP converter: also run the tests with `solidcraft-cli` off `PATH` and
`FLUIDCRAFT_SOLIDCRAFT` unset. A test that needs the real converter is `#[ignore]`d.

GUI changes also run `cargo clippy --features gui-tests --all-targets -- -D warnings` and
`cargo test --features gui-tests`. Attach screenshots for GUI changes: produce them with
`FLUIDCRAFT_SHOTS_DIR=<folder> cargo test --features gui-tests --bin fluidcraft-gui screenshot_scenes -- --ignored`
([details](docs/gui.md)), check them for private content and attach the relevant ones. A new scene is
named by a slug (`"boundary-condition-dialog"`), never a number: the files are numbered
in the order they are written.

A user-visible change adds one changelog fragment, `changes/<PR-or-issue>-<slug>.md`,
instead of editing `CHANGELOG.md`; [changes/README.md](changes/README.md) gives the format,
and `scripts/assemble_changelog.py` assembles the fragments into `CHANGELOG.md` at a release.

Read [validation](docs/validation.md) for numerical, geometry and real-tool changes.
Report commands, versions, results and gaps: skipped, unavailable and failed checks are
not passes. `scripts/pr_evidence.py --log <cargo test log> --pr <number>` prints an
Evidence block (head, base, test counts, CI checks) to paste into the pull request; print
it again after every push. Explain omitted application checks on documentation changes; CI still runs.

### Mutation testing

[cargo-mutants](https://mutants.rs) breaks code in small ways (a `+` becomes `-`, a
result becomes its default) and reports each change no test notices. It does not run on
pull requests: the weekly workflow (`.github/workflows/mutants.yml`) runs it every Monday
on `main`, over the Rust code changed since the last weekly run that passed (a week of
`main` the first time). It is advisory: a failed week opens or updates one tracking issue,
"Weekly mutation testing finds untested code on main", listing the mutants no test caught
and those whose tests timed out, with the run's address; a closed one is reopened. Fix it
in a normal pull request. A failed week leaves its starting point where it was, so its
mutants are reported again each week until a weekly run passes. The library and CLI are
mutated; the GUI binary is not yet: it needs the `gui` feature and its whole GUI test
suite for each mutant (`.cargo/mutants.toml`).

Running it yourself before a pull request is optional, and catches the same mutants
before the weekly run does:

~~~sh
cargo install --locked cargo-mutants@27.1.0
git diff origin/main...HEAD > pr.diff
cargo mutants --in-diff pr.diff
~~~

The workflow mutates the checkout in place (`--in-place`, so the cached build is reused)
and splits the mutants into four shards, one runner each (`--shard k/4`). Locally,
`--in-place` reuses your `target` too, but do not edit or build the tree while it runs.

`mutants.out/missed.txt` lists the mutants no test caught: add the test that catches
each. A timeout (exit code 3, `mutants.out/timeout.txt`) is not a surviving mutant: the
mutation usually made a loop endless, or the timeout is too low; the job says which it
was. A job cut short by its time limit gives no verdict at all. When no test should be
written (logging, a message's wording, a mutant equivalent to the original), add its
regex to `exclude_re` in `.cargo/mutants.toml` with the reason on the line above, and say
so in the pull request; the reviewer checks the reason.

## Independent review and merge

Reviewers check changes against [CODING_STANDARDS.md](CODING_STANDARDS.md).
Base pull requests on `main`; CI fails a pull request with any other base.
Request review after acceptance evidence and privacy inspection. Titles and summaries
must stand alone without chat context. Link the issue and dependency evidence.
Before merge, an independent reviewer (a second agent with a fresh context, or a person
who is not the author) inspects the diff and evidence and records a verdict in the pull
request. The verdict inspects the change itself; it does not repeat the author's report.
Address findings, rerun checks and renew review after material changes. The owner merges
only after the latest verdict says ready and the required checks pass. Without an
independent verdict, leave the PR pending. Owner scope approval does not replace
independent review.

GitHub approvals are not required: agents and the owner work under one account, and
GitHub does not let an author approve their own pull request. CODEOWNERS asks the owner to
review pull requests from other contributors; it does not block a merge.

**Enforcement.** The `main` ruleset enforces the required checks (build, lint, privacy,
pr-base, gui), blocks force-pushes and deletion of `main`, and has no bypass. The
independent review is policy: the owner checks for its verdict before merging.

Follow [privacy](docs/privacy.md) before external writes. Publication and releases require
explicit owner authorization. Follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Releases

A release follows [ADR 0022](docs/adr/0022-ci-builds-and-tests-releases-and-the-owner-signs-and-publishes-them.md).
The commands, workflows and checks are in
[packaging/linux/README.md](packaging/linux/README.md); this list says who does what.

Once, before the first release (the owner):

- Create the ML-DSA-87 signing key on your own machine, with a password and a backup
  ([ADR 0019](docs/adr/0019-linux-installs-are-a-user-level-appimage-and-updates-are-signed-with-ml-dsa.md)),
  and add its public block to `data/update-key.pem` by pull request. A release can't be
  made without it: the install script refuses to be written and the release workflow
  refuses the commit.
- Turn on immutable releases in the repository settings.
- Store a fine-grained token with only "Administration: read" on this repository as the
  secret `RELEASE_SETTINGS_TOKEN` (the pre-publish check reads the immutable-releases
  setting with it).
- Create an AUR account and submit `openfoam14-bin` (`packaging/aur/openfoam14-bin`).
- Do one full dry run of the release workflow, the signing script and the pre-publish
  check with a throwaway key and a draft release, then delete the draft.

Each release:

1. **Release pull request** (an agent prepares it, the owner merges it): the version in
   `Cargo.toml`, `[Unreleased]` in CHANGELOG.md turned into that version's dated
   section, and the README's install command pointing at the version. Its merge commit
   is the **release commit**. Check the build runner's label here too (below).
2. **Release workflow** (CI, started by hand on `main` with the release commit's full
   SHA): builds, runs the install tests and the pipe verification, and only then
   creates the draft release.
3. **Signing** (the owner, on your own machine): `scripts/sign_release.py` checks the
   draft, uploads the example packs, signs `latest.json` and uploads its signature.
4. **Pre-publish check** (CI, started by hand): passes only when the draft can be
   published.
5. **Publish** (the owner; it can't be undone): publish the draft as the latest
   release.
6. **Download check** (CI, runs when the release is published): installs the
   published release as a user would and solves the small test case.
7. **AUR** (the owner): push `fluidcraft-bin` with the PKGBUILD the release workflow
   wrote, then start the Arch download check by hand.
8. **Close-out** (an agent): record the release and its runs on the release issue.

**README pictures.** The pictures in `docs/images/readme/` are drawn by the app
(`src/bin/gui/readme_scenes.rs`) and regenerated for each release, in its release pull
request. The logo at the top is the app's icon (`packaging/linux/icons/256x256.png`).
Home, the pipe's Geometry and Boundary conditions and the logo's External volume need
only the STEP converter, and run with every GUI test run. The pipe's results, the
logo's cells (its saved results on a Plane through the letters, zoomed in) and the
animation at the top of the README need solved cases: the pipe example as Home →
Examples downloads it, and the solved logo study (the letters
`tests/fixtures/readme/FC-exo2-italic.step` in an External volume, with saved times
over one shedding period). Without them those pictures are skipped. The module's comment gives
the command. Check every picture for private content before committing it.

**Build runner.** The release files are built on the oldest Ubuntu LTS runner GitHub
offers, named by a fixed label in `.github/workflows/package.yml` (`ubuntu-22.04`).
GitHub retires that runner on 2027-04-17 (brownouts from 2027-03-23); the label doesn't
move on its own. The release pull request moves it, and the start check's matrix, to
the next oldest LTS (`ubuntu-24.04`) once GitHub has announced the retirement, and in
any case before that date.

**A broken published release** can't be changed or deleted. The owner marks it as a
pre-release and adds a line to its notes pointing to the fix; the update button and
the install script then skip it. The fix ships as the next patch version through the
same steps. Never delete a published release or try a failed download check again
quietly.
