# Release testing installs from scratch on Arch and the newest Ubuntu LTS

The first release must install with one command or one click, solver included, and work on every supported system (ADR 0018: Arch and the newest Ubuntu LTS). Unit tests can't show that: a release can pass them all and still fail to install, fail to find its solver or fail to start. So, apart from the checks every pull request already runs, CI installs Fluidcraft from scratch the way a user would, and runs a real case.

- **Every pull request:** the checks that run today (build, tests, GUI tests, lint, privacy and the base-branch check) stay the required checks. The release binary is built on the oldest Ubuntu LTS that GitHub's hosted runners offer (ADR 0019), so a change that breaks the release build fails on its own pull request. A pull request that changes packaging, the install script or the workflows also runs the install test below.
- **The install test:** on a clean Arch (a container) and a clean newest Ubuntu LTS (`ubuntu-latest`), CI:
  - installs Fluidcraft through the documented route: the AUR `-bin` package on Arch, the install script and AppImage on Ubuntu;
  - checks that a tampered download is refused;
  - sets up the solver through the app's own "Set up solver" step;
  - starts the app on a virtual display, checks that it stays up and keeps a screenshot;
  - meshes and solves a small test case with the app and checks its result: the pipe on a coarse mesh, so the test takes minutes. The full pipe example and its reference check run before every release.

  The download and its manifest are built from the commit under test and signed with a throwaway key made for that run; the real signing key never reaches CI.
- **Nightly:** the install test runs on `main` every night when there are new commits. A failure opens or updates one tracking issue.
- **Release:** the install test runs again on the release commit, then the pipe verification tests on 4 ranks. After the files are published, a download check installs from the published release with the real public key. A release is not published unless the install test passed on that exact commit.
- **No version numbers:** the tests use moving targets (the newest Arch, `ubuntu-latest`), so they follow new releases without edits.
- **Usable is still a person's call:** CI proves that the app installs, starts and solves. Whether the GUI is final and usable is signed off by the owner from the screenshot gallery.

## Considered options

- **Testing every Ubuntu LTS (22.04, 24.04 and 26.04):** rejected along with promising them (ADR 0018). Older releases still benefit from the old build host.
- **Making the install test a required check on every pull request:** rejected. It is slow, and it would block unrelated changes whenever an outside download fails. Running it on every packaging change, nightly and before every release catches the same problems.
- **Signing test downloads with the real key in CI:** rejected. The key stays offline with the maintainer (ADR 0019).

## Consequences

- CI needs a way to drive the app's solver setup and a solve (the install test's small case, and the pipe example before a release) without a person, using the same code paths a user would.
- Installing the solver from openfoam.org in CI depends on openfoam.org being reachable; a failure caused by a download is retried before anyone treats it as a broken release.
