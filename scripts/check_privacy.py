#!/usr/bin/env python3
"""Conservative byte-pattern guard; manual publication review remains required."""
import argparse
import re
import subprocess
from pathlib import Path

RULES = {
    "private-path": rb"(?i)(?:/(?:home|Users|mnt|media)/[^\s<>\"']+|[A-Z]:\\Users\\[^\s<>\"']+)",
    "private-network": rb"\b(?:10\.\d{1,3}\.\d{1,3}\.\d{1,3}|192\.168\.\d{1,3}\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3})\b",
    "credential": rb"(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[A-Z0-9]{16}|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|(?i:bearer)\s+[A-Za-z0-9._-]{20,})",
    "credential-url": rb"https?://[^\s/:]+:[^\s/@]+@",
}


def findings(data):
    return [name for name, pattern in RULES.items() if re.search(pattern, data)]


def git(*args):
    return subprocess.run(['git', *args], check=True, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE).stdout


def scan(base=None):
    root = Path(git('rev-parse', '--show-toplevel').decode().strip())
    reports = []
    for index, raw in enumerate(git('-C', str(root), 'ls-files', '--full-name', '-z').split(b'\0')):
        if not raw:
            continue
        path = root / raw.decode('utf-8', 'surrogateescape')
        # Never follow symlinks into private data outside the repository.
        data = path.readlink().as_posix().encode() if path.is_symlink() else path.read_bytes()
        for category in findings(raw + b'\n' + data):
            reports.append(f'file item {index + 1}: {category} [redacted]')
    if base:
        # Resolve to a commit first: do not interpret user input as log options.
        base = git('rev-parse', '--verify', '--end-of-options', base + '^{commit}').decode().strip()
    revision = base + '..HEAD' if base else 'HEAD'
    messages = git('log', '--format=%B%x00', revision, '--').split(b'\0')
    for index, message in enumerate(messages):
        for category in findings(message):
            reports.append(f'commit item {index + 1}: {category} [redacted]')
    return reports


class RedactedParser(argparse.ArgumentParser):
    def error(self, message):
        self.exit(2, 'Privacy check incomplete: invalid arguments [redacted]\n')


def main():
    parser = RedactedParser(prog='check_privacy.py', description=__doc__)
    parser.add_argument('--base', help='last commit accepted at destination')
    args = parser.parse_args()
    try:
        reports = scan(args.base)
    except (OSError, subprocess.CalledProcessError, UnicodeError):
        print('Privacy check incomplete: repository read or revision error [redacted]')
        return 2
    for report in reports:
        print(report)
    print(f'Privacy check: {len(reports)} finding(s); manual review still required.')
    return 1 if reports else 0


if __name__ == '__main__':
    raise SystemExit(main())
