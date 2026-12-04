# CI builds and tests each release, and the owner signs and publishes it

The first release (#82) needs a fixed order of steps, with a clear owner for each one and a check before every step that can't be undone. ADR 0019 keeps the signing key offline with the maintainer, ADR 0020 says what is tested, and ADR 0021 says what the update button trusts. With immutable releases on, a published release's files and tag can't be changed or deleted, and a deleted release's tag name can't be used again. So everything is checked while the release is still a draft, and mistakes after publishing are fixed with a new version.

The first release is **v0.1.0**: the version in `Cargo.toml` today, and the version the example catalogue's download address already names.

## Before the first release (once)

- The release criteria in #82 are met: every open pull request has reached its end state (#87), the owner has signed off the GUI (#88), and the pipe example has been rebuilt and re-pinned (#81).
- The owner creates the ML-DSA-87 signing key on their own machine, protected by a password and backed up (ADR 0019). The public key is committed to the app through a normal pull request.
- The owner turns on immutable releases in the repository settings. They were still off on 2026-12-04.
- The owner creates an AUR account. The solver's `-bin` package (ADR 0018) is submitted to the AUR, so the install test on Arch can use the real package. The `fluidcraft-bin` name was free on 2026-12-04.
- The release workflow, the signing script and the pre-publish check below have done one full dry run with a throwaway key and a draft release, and the draft was then deleted. A deleted draft has no tag, so this uses up no version number.

## The steps

1. **Release pull request** (an agent prepares it; the owner merges it). It sets the version, turns `[Unreleased]` in the CHANGELOG into that version's section with the date, and points the install instructions at the version. It runs the normal checks, plus the install test because it changes packaging. The merge commit is the **release commit**. Other pull requests may merge afterwards, because every later step names this commit, never "the tip of `main`".
2. **Release workflow** (CI, started by hand with the release commit). It builds the AppImage on the oldest Ubuntu LTS runner, the binary archive that the AUR package repackages, and the install script. It then writes an unsigned `latest.json` (ADR 0021): the version, the date, the notes taken from that version's CHANGELOG section, and each download's name, URL and SHA-256. It runs the install test on Arch and the newest Ubuntu LTS with a throwaway key, then the pipe verification tests on 4 ranks (ADR 0020). Only when all of these pass does it create a **draft** release `v<version>` for the release commit and attach the files and `latest.json`. If anything fails, nothing is created: the fix goes through a new pull request, which gives a new release commit.
3. **Signing** (the owner, on their own machine, with one script). The script downloads the draft's files and stops at the first problem:
   - every file's SHA-256 matches `latest.json`;
   - the version in `latest.json` matches the tag and the release commit's `Cargo.toml`, and its notes match that version's CHANGELOG section;
   - the example packs, packed again, match the catalogue pins of the release commit, and are then uploaded to the draft (`scripts/release_example_packs.py --publish`);
   - `latest.json` is signed (the key's password is asked for here), and the signature is checked against the public key in the release commit before `latest.json.sig` is uploaded.
4. **Pre-publish check** (CI, started by hand). It reads the draft and passes only when all of these are true: the draft has exactly the expected files; each one matches the signed `latest.json`; the signature checks out against the public key in the release commit; the example packs match the catalogue; the release workflow's install test passed on this exact commit; immutable releases are on; and the tag doesn't exist yet. It prints the list with each result.
5. **Publish** (the owner; this can't be undone). The owner publishes the draft as the latest release. GitHub creates and locks the tag and records a release attestation.
6. **Download check** (CI, which runs when the release is published). On the newest Ubuntu LTS, it installs from the published release the way a user would, without a GitHub account and with the real public key, then sets up the solver and solves the install test's small case (the pipe on a coarse mesh, ADR 0020) and checks its result. The full pipe example already ran on the release commit in step 2. It checks that each example pack downloads anonymously at its pinned size (#73's check) and that `gh release verify` accepts the release attestation.
7. **AUR** (the owner). The owner pushes `fluidcraft-bin`, pinned to the SHA-256 of the published archive, using the PKGBUILD that the release workflow wrote. The owner then starts the Arch download check by hand with the version: CI installs `fluidcraft-bin` from the AUR with the README's commands, starts the app, sets up the solver and solves the small case in the same way.
8. **Close-out** (an agent). It records the release on #82 with links to the runs above. A failed download check is handled as described below, not by trying again quietly.

## When something is wrong after publishing

The files and the tag can't be changed, but the release's notes and its pre-release mark can. If a published release is broken, the owner marks it as a pre-release and adds a line to its notes pointing to the fix. The update button never offers a pre-release (ADR 0021), and GitHub's latest release skips pre-releases, so neither the install script nor the update button finds the broken version. The fix ships as the next patch version through the same steps. Published releases are never deleted.

## Considered options

- **Signing in CI with a stored key:** rejected by ADR 0019. CI prepares everything up to the signature, and the owner's step only checks, signs and uploads.
- **Publishing automatically after signing:** rejected. Publishing can't be undone, so it is a separate act by the owner, after the pre-publish check has passed.
- **Releasing on a tag push:** rejected. With immutable releases, the tag should first appear when the release is published. A pushed tag could be moved or deleted before then, and nothing would check it.
- **Building the example packs in CI:** rejected for now. The pack holds solved results, which need OpenFOAM and a long solve, and its pin is already in the release commit. Signing packs it again and checks it against that pin.
- **Deleting a broken release and publishing it again:** not possible with immutable releases: the tag name can't be used again. Marking the release as a pre-release and fixing forward is the only route.

## Consequences

- New work before release: the release workflow, the signing script, the pre-publish check, the download check, the AUR PKGBUILD template and a "release" section in CONTRIBUTING.md that lists these steps.
- The owner's part of a release is four acts: merging the release pull request, running the signing script, publishing, and pushing to the AUR. Everything else is CI or an agent, and every step after the merge is pinned to the release commit.
- The install test needs a way to sign with a throwaway key and to point the app at that key, without changing the key built into release builds.
