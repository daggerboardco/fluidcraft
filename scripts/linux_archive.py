"""Pack the release binaries into the archive the AUR `fluidcraft-bin` package installs.

Layout (packaging/linux/README.md): one top folder `fluidcraft-<version>-x86_64/`
holding a `usr/` tree that a PKGBUILD copies into the package as it is:
both programs, the menu entry, the icons and the licence notices. The same
input always gives the same bytes, so the archive's SHA-256 can be pinned.
"""
import argparse
import gzip
import io
from pathlib import Path
import re
import sys
import tarfile

ROOT = Path(__file__).resolve().parent.parent
LINUX = ROOT / 'packaging/linux'
PROGRAMS = ('fluidcraft', 'fluidcraft-gui')
# 2026-01-01T00:00:00Z: a fixed time keeps the archive the same for the same input.
MTIME = 1767225600


def cargo_version():
    """The `[package]` version in Cargo.toml (the first `version = ` line)."""
    text = (ROOT / 'Cargo.toml').read_text()
    return re.search(r'^version = "([^"]+)"', text, re.MULTILINE).group(1)


def contents(bin_dir):
    """(path inside `usr/`, source file, mode) for every file, in a fixed order."""
    files = [(f'bin/{name}', Path(bin_dir) / name, 0o755) for name in PROGRAMS]
    files.append(('share/applications/fluidcraft-gui.desktop',
                  LINUX / 'fluidcraft-gui.desktop', 0o644))
    for icon in sorted((LINUX / 'icons').glob('*.png')):
        files.append((f'share/icons/hicolor/{icon.stem}/apps/fluidcraft-gui.png', icon, 0o644))
    files.append(('share/icons/hicolor/scalable/apps/fluidcraft-gui.svg',
                  LINUX / 'fluidcraft.svg', 0o644))
    files.append(('share/licenses/fluidcraft/LICENSE', ROOT / 'LICENSE', 0o644))
    for notice in sorted((ROOT / 'LICENSES').iterdir()):
        files.append((f'share/licenses/fluidcraft/LICENSES/{notice.name}', notice, 0o644))
    return files


def write_archive(bin_dir, out, version):
    missing = [name for name in PROGRAMS if not (Path(bin_dir) / name).is_file()]
    if missing:
        raise FileNotFoundError(f"not built: {', '.join(missing)} (in {bin_dir})")
    top = f'fluidcraft-{version}-x86_64'
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode='w', format=tarfile.PAX_FORMAT) as tar:
        folders = set()
        for name, source, mode in contents(bin_dir):
            parts = f'{top}/usr/{name}'.split('/')
            for depth in range(1, len(parts)):
                folder = '/'.join(parts[:depth])
                if folder not in folders:
                    folders.add(folder)
                    tar.addfile(member(folder, tarfile.DIRTYPE, 0o755))
            data = source.read_bytes()
            info = member('/'.join(parts), tarfile.REGTYPE, mode)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    path = out / f'{top}.tar.gz'
    with open(path, 'wb') as file:
        with gzip.GzipFile(filename='', mode='wb', fileobj=file, mtime=0) as gz:
            gz.write(raw.getvalue())
    return path


def member(name, kind, mode):
    info = tarfile.TarInfo(name)
    info.type = kind
    info.mode = mode
    info.mtime = MTIME
    info.uid = info.gid = 0
    info.uname = info.gname = 'root'
    return info


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, default=ROOT / 'target/release',
                        help='folder holding the release builds of both programs')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--version', default=None, help='defaults to the Cargo.toml version')
    args = parser.parse_args(argv)
    try:
        path = write_archive(args.bin_dir, args.out, args.version or cargo_version())
    except FileNotFoundError as error:
        print(f'linux_archive: {error}', file=sys.stderr)
        return 1
    print(path)
    return 0


if __name__ == '__main__':
    sys.exit(main())
