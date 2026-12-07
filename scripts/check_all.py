#!/usr/bin/env python3
"""Run every check CI runs, in CI's order, against the working tree.

Usage:
    scripts/check_all.py [--base <commit>] [--quick]

The steps mirror .github/workflows/ci.yml job by job. The script stops at the
first failure and prints the command that failed, so one run tells you exactly
what to fix.

Run it at the exact commit you are about to push, after your last file is
written: a check run before the final commit cannot see what that commit
added. (PR #180's changelog fragment tripped the glossary check after the
code had already passed it.)

Options:
    --base <commit>   scan only lines added since <commit> (check_privacy.py).
                      Default: origin/main when that ref exists, otherwise no
                      base (the privacy guard then scans all tracked content).
    --quick           skip the release build and the two CLI integration
                      suites that run the built binary; keeps lint, wording,
                      privacy and test checks.
"""

import argparse
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# (name, command, environment or None, needs-release-build or False)
STEPS = [
    ("build (release)", ["cargo", "build", "--release"], None, False),
    ("test", ["cargo", "test"], None, False),
    (
        "test read-only inspection",
        [sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_results.py"],
        {"FLUIDCRAFT_TEST_BINARY": "target/release/fluidcraft", "PYTHONDONTWRITEBYTECODE": "1"},
        True,
    ),
    (
        "test material CLI integration",
        [sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_materials.py"],
        {"FLUIDCRAFT_TEST_BINARY": "target/release/fluidcraft", "PYTHONDONTWRITEBYTECODE": "1"},
        True,
    ),
    ("clippy", ["cargo", "clippy", "--", "-D", "warnings"], None, False),
    ("fmt check", ["cargo", "fmt", "--", "--check"], None, False),
    (
        "test privacy guard",
        [sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_*.py"],
        None,
        False,
    ),
    ("check changelog fragments", [sys.executable, "scripts/assemble_changelog.py", "--check"], None, False),
    ("check glossary wording", [sys.executable, "scripts/check_glossary.py"], None, False),
    ("scan tracked content", None, None, False),  # privacy scan; base filled in below
    ("clippy (GUI)", ["cargo", "clippy", "--features", "gui-tests", "--all-targets", "--", "-D", "warnings"], None, False),
    ("test (GUI)", ["cargo", "test", "--features", "gui-tests"], None, False),
]

QUICK_SKIP = {"build (release)", "test read-only inspection", "test material CLI integration"}


def privacy_base(args_base):
    if args_base:
        return args_base
    result = subprocess.run(
        ["git", "rev-parse", "--verify", "origin/main"], cwd=ROOT, capture_output=True
    )
    return None if result.returncode != 0 else "origin/main"


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--base", help="base commit for the privacy scan (default: origin/main)")
    parser.add_argument("--quick", action="store_true", help="skip the release build and its test suites")
    args = parser.parse_args()

    base = privacy_base(args.base)
    os.chdir(ROOT)
    ran = 0
    for name, command, env, needs_build in STEPS:
        if args.quick and name in QUICK_SKIP:
            continue
        if name == "scan tracked content":
            command = [sys.executable, "scripts/check_privacy.py"]
            if base:
                command += ["--base", base]
            env = None
        if needs_build and not os.access(os.path.join(ROOT, "target/release/fluidcraft"), os.X_OK):
            print(f"check_all: {name} needs the release build; run without --quick first", file=sys.stderr)
            return 1
        print(f"==> {name}", flush=True)
        result = subprocess.run(command, cwd=ROOT, env={**os.environ, **(env or {})})
        if result.returncode != 0:
            print(f"check_all: FAILED at '{name}' (exit {result.returncode})", file=sys.stderr)
            return result.returncode
        ran += 1
    print(f"check_all: all {ran} checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
