#!/usr/bin/env python3
"""Conservative byte-pattern guard; manual publication review remains required."""
import argparse
import hashlib
import re
import subprocess
from pathlib import Path

RULES = {
    "private-path": rb"(?i)(?:/(?:home|Users|mnt|media)/[^\s<>\"']+|[A-Z]:\\Users\\[^\s<>\"']+)",
    "private-network": rb"\b(?:10\.\d{1,3}\.\d{1,3}\.\d{1,3}|192\.168\.\d{1,3}\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3})\b",
    "credential": rb"(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[A-Z0-9]{16}|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|(?i:bearer)\s+[A-Za-z0-9._-]{20,})",
    "credential-url": rb"https?://[^\s/:]+:[^\s/@]+@",
}

# SHA-256 of lowercase names of proprietary engineering software (CFD, CAD and simulation
# tools) and of the companies behind it.
# Only the hashes are published; never add the names themselves anywhere in the repository.
NAME_HASHES = frozenset({
    '01f8175a6081d926cc70ab44f8c9a39898d2029f1a02d908733d6e72308f5976',
    '02a5bee4b7ecb8165d595d28c8c68268ab9b17fca6d75e43680680942fb01870',
    '063de0773639dd9f2b3047465a825bea1c752c53177f51acd573cf1e17accdbc',
    '0e1bda8f8ad956ee57be8fb6a7c0c1925343a378d9536b02d7945bca3f43f9b0',
    '0e364c206974b5d9564601b5a8c51a27131ccc514af2af4b8904cc0b4e3bf06b',
    '13aafeb0d829e0e54b2a6b43ccd976aa9a8435159b67c0da601c5e2032610057',
    '1c0b78f5409512d7d91ac065f5dc1c59892453e5505b9469fe61a6bafbefbc58',
    '1ec201e53077ee19e1fd01d17a021e353004ac534fcab2292f81e869dc2f4303',
    '2552a9843c49f92bc3234007a066238277bb36eb64adf71c1b11da60b6d99e71',
    '320d597682ed208cdaa58f77d17df6037e29f3c48323d6d16b23e0ca18f97788',
    '4dc291ad2a05eb712070be663cfc47b0f2ad94cb19f665c647e5fcb7c715877c',
    '53417abe85d25566da15bf38ad996a0590584aa2444ca6f4746b42f2a8c7eb1d',
    '8d1a62f07ef3dba0af4bb9fc5e08ba6ea0766bf5c832f43d9dc52ceec7afa114',
    '8e75ea750088801c9ffceae46bdec4a21ec36398d85668afe37e1bab0e32604a',
    '9d8f770f1fa560832fd24cb788e9663221b270d299735dea415e5c6c09af287c',
    'eecae6e142a600908d70106fc4693173980030a6db7fe31535a833fe7a11eabe',
    'fee6fd0cc1707a180d7981bec65872f618dc323a577e3ac95a24a3b24e8bf52d',
})


def tokens(data):
    """Lowercase alphanumeric runs, then each adjacent pair joined, so names
    written with a hyphen, space or other separator between parts match too."""
    words = [w for w in re.split(rb'[^a-z0-9]+', data.lower()) if w]
    yield from words
    for first, second in zip(words, words[1:]):
        yield first + second


def names_hashed(data, hashes=None):
    hashes = NAME_HASHES if hashes is None else hashes
    return any(hashlib.sha256(token).hexdigest() in hashes for token in set(tokens(data)))


def findings(data):
    found = [name for name, pattern in RULES.items() if re.search(pattern, data)]
    if names_hashed(data):
        found.append('proprietary-name')
    return found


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
