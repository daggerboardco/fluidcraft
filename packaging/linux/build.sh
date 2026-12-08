#!/usr/bin/env bash
# Build the Linux release files into dist/ (packaging/linux/README.md):
#   Fluidcraft-<version>-x86_64.AppImage   the GUI, with its icon and menu entry
#   fluidcraft-<version>-x86_64.tar.gz     both programs for the AUR package
#   install.sh                             the user-level install script (ADR 0019)
#   SHA256SUMS
# Needs Rust, cargo-packager 0.11.8 and eframe's build headers. CI runs it on
# the oldest Ubuntu LTS runner (.github/workflows/package.yml).
set -euo pipefail
cd "$(dirname "$0")/../.."

# Absolute: the cache folder below must be (the XDG rules ignore relative ones).
target_dir="$(realpath -m "${CARGO_TARGET_DIR:-target}")"
version="$(python3 -c 'import sys; sys.path.insert(0, "scripts"); import linux_archive; print(linux_archive.cargo_version())')"

# The two parts of the AppImage that don't come from this repository, pinned by
# SHA-256 (LICENSES/DEPENDENCIES.md, Linux packaging tools).
apprun_url=https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
apprun_sha256=f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

fetch() { # fetch <url> <sha256> <file>: download and check, or stop
  curl -fsSL --retry 3 -o "$3" "$1"
  echo "$2  $3" | sha256sum -c --quiet - || { echo "build.sh: $1 doesn't match its SHA-256" >&2; exit 1; }
  chmod 755 "$3"
}

cargo build --release --locked --features gui,spnav --bins

# cargo-packager 0.11.8 downloads its AppImage tools into its cache folder only
# when they are missing. A fresh cache per build, seeded with the pinned AppRun:
# the one it downloads itself is stored as mode 0744, which appimagetool refuses
# and which users other than the owner can't run (fixed upstream after 0.11.8).
export XDG_CACHE_HOME="$target_dir/appimage-cache"
rm -rf "$XDG_CACHE_HOME"
mkdir -p "$XDG_CACHE_HOME/.cargo-packager/AppImage"
fetch "$apprun_url" "$apprun_sha256" "$XDG_CACHE_HOME/.cargo-packager/AppImage/AppRun-x86_64"
fetch "$runtime_url" "$runtime_sha256" "$XDG_CACHE_HOME/runtime-x86_64"
# linuxdeploy-plugin-appimage passes this to appimagetool as --runtime-file.
export LDAI_RUNTIME_FILE="$XDG_CACHE_HOME/runtime-x86_64"
# The packaging tools are AppImages themselves; extracting them instead of
# mounting them works without FUSE (containers, locked-down runners).
APPIMAGE_EXTRACT_AND_RUN=1 cargo packager --release

rm -rf dist
mkdir -p dist
cp "$target_dir/release/fluidcraft-gui_${version}_x86_64.AppImage" \
   "dist/Fluidcraft-${version}-x86_64.AppImage"
chmod 755 "dist/Fluidcraft-${version}-x86_64.AppImage"
python3 scripts/linux_archive.py --bin-dir "$target_dir/release" --out dist --version "$version"
# The install script the README's command runs, with this commit's update key and
# icon. Until data/update-key.pem holds the release key, a build gets a TEST
# script with a committed key whose private half was deleted, so it can't check
# a real release; the release workflow refuses to release without the key.
if grep -q -- '-----BEGIN PUBLIC KEY-----' data/update-key.pem; then
  python3 scripts/install_script.py --out dist/install.sh
else
  echo "data/update-key.pem holds no release key yet: dist/install.sh is a test script." >&2
  python3 scripts/install_script.py --test-key tests/fixtures/update/public.pem --out dist/install.sh
fi
(cd dist && sha256sum -- * > SHA256SUMS && cat SHA256SUMS)
