### Repository

- One command runs every CI check, in CI's order, against the working tree: `python3 scripts/check_all.py` (`--quick` skips the release build, `--base` feeds the privacy scan). CONTRIBUTING.md points at it and asks for it at the exact commit you push, after the last file is written (#181).
