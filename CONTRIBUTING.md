# Contributing to Fluidcraft

## Contribution license

Fluidcraft uses Apache-2.0 only for its own code and documentation; see [LICENSE](LICENSE).
Unless explicitly stated otherwise, contributions intentionally submitted for inclusion
are under Apache-2.0, as described in section 5 of that license. Submit only work you
have authority to contribute. Identify third-party material and preserve its licenses
and notices; dependency license alternatives do not dual-license Fluidcraft.

Humans and agents meet identical review and evidence standards. Read [the roadmap](roadmap.md)
and [AGENTS.md](AGENTS.md) before work.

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
Run existing CI checks and the privacy guard:

~~~sh
cargo build --release
cargo test
cargo clippy -- -D warnings
cargo fmt -- --check
python3 -m unittest discover -s scripts -p 'test_*.py'
python3 scripts/check_privacy.py --base <base-commit>
~~~

GUI changes also run `cargo clippy --features gui-tests --all-targets -- -D warnings` and
`cargo test --features gui-tests`. Attach screenshots for GUI changes: produce them with
`FLUIDCRAFT_SHOTS_DIR=<folder> cargo test --features gui-tests --bin fluidcraft-gui screenshot_scenes -- --ignored`
([details](docs/gui.md)), check them for private content and attach the relevant ones.

Read [validation](docs/validation.md) for numerical, geometry and real-tool changes.
Report commands, versions, results and gaps: skipped, unavailable and failed checks are
not passes. Explain omitted application checks on documentation changes; CI still runs.

## Independent review and merge

Reviewers check changes against [CODING_STANDARDS.md](CODING_STANDARDS.md).
Base pull requests on `master`; CI fails a pull request with any other base.
Request review after acceptance evidence and privacy inspection. Titles and summaries
must stand alone without chat context. Link the issue and dependency evidence.
At least one independent qualified reviewer must approve, with code-owner review for owned
paths. Authors cannot approve their own changes, human or agent. A second agent must inspect
the diff and evidence independently, not repeat the author's report. Address findings,
rerun checks and renew review after material changes. Build, lint and privacy checks must
pass. There is no admin self-merge exception. Without an independent reviewer, leave the
PR pending. Owner scope approval does not replace independent review.

**Enforcement gap:** the private repository's GitHub protection endpoint returned HTTP 403
because of a hosting-plan restriction. These are contributor policies, not verified
server-enforced gates. [Issue #18](https://github.com/daggerboardco/fluidcraft/issues/18)
tracks enforcement. CODEOWNERS is the ownership map; its presence alone does not enforce
reviews. Do not bypass policy because the UI permits it.

Follow [privacy](docs/privacy.md) before external writes. Publication and releases require
explicit owner authorization. Follow the [Code of Conduct](CODE_OF_CONDUCT.md).
