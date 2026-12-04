# Linux release files

How the Linux release files are built (ADR 0019). CI builds them in
`.github/workflows/package.yml`; `bash packaging/linux/build.sh` builds the same
files locally into `dist/`.

| File | What it is |
|---|---|
| `Fluidcraft-<version>-x86_64.AppImage` | The app (`fluidcraft-gui`) with its icon and menu entry, built by cargo-packager. Also holds the `fluidcraft` command-line program. |
| `fluidcraft-<version>-x86_64.tar.gz` | Both programs, the menu entry and the icons, for the AUR `fluidcraft-bin` package. |
| `SHA256SUMS` | The SHA-256 of both files. |

`<version>` is the `[package]` version in `Cargo.toml`.

## Build host

The files are built on the oldest Ubuntu LTS that GitHub's hosted runners offer
(`ubuntu-22.04` until it is retired on 2027-04-17), so the programs need no
newer C library than that release has, and run on every newer one. CI then starts
the same AppImage on that runner and on `ubuntu-latest`.

## What the build needs

- Rust (the `rust-version` in `Cargo.toml` or newer).
- cargo-packager 0.11.8, a cargo subcommand: `cargo install cargo-packager --version 0.11.8 --locked`.
  It is a build tool, not a dependency of the app. Its settings are
  `[package.metadata.packager]` in `Cargo.toml`.
- eframe's build headers: `libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`, and `file`.
- Network access: cargo-packager downloads its AppImage tools (`AppRun`,
  `linuxdeploy` and `linuxdeploy-plugin-appimage`) on first use.

## Files in this folder

- `fluidcraft-gui.desktop`: the menu entry, used as it is in the AppImage and the archive.
- `fluidcraft.svg`: the icon. `icons/<size>.png` are drawn from it with
  `rsvg-convert -w <n> -h <n> fluidcraft.svg -o icons/<n>x<n>.png`
  for n = 32, 64, 128, 256 and 512.
- `build.sh`: builds everything into `dist/`.

The icon name and the menu entry's file name are `fluidcraft-gui`, the name of
the main program: cargo-packager names the AppImage's icon after it.

## The binary archive

`scripts/linux_archive.py` writes it; the same input always gives the same bytes
(fixed times, owner root, sorted entries), so a PKGBUILD can pin its SHA-256.

```text
fluidcraft-<version>-x86_64/
  usr/bin/fluidcraft                                        0755
  usr/bin/fluidcraft-gui                                    0755
  usr/share/applications/fluidcraft-gui.desktop
  usr/share/icons/hicolor/<n>x<n>/apps/fluidcraft-gui.png   n = 32, 64, 128, 256, 512
  usr/share/icons/hicolor/scalable/apps/fluidcraft-gui.svg
  usr/share/licenses/fluidcraft/LICENSE
  usr/share/licenses/fluidcraft/LICENSES/...                the third-party notices
```

A PKGBUILD installs it with `cp -a "$srcdir/fluidcraft-$pkgver-x86_64/usr" "$pkgdir/"`.

## Inside the AppImage

```text
AppRun                 starts usr/bin/fluidcraft-gui
fluidcraft-gui.desktop the menu entry (link)
fluidcraft-gui.png     the icon (link), and .DirIcon
usr/bin/fluidcraft-gui
usr/bin/fluidcraft
usr/share/applications/fluidcraft-gui.desktop
usr/share/icons/hicolor/<n>x<n>/apps/fluidcraft-gui.png
usr/share/licenses/fluidcraft/
```

The display libraries (X11, Wayland, Vulkan and OpenGL) come from the system,
as for a build from source; the AppImage doesn't carry them.

## Checking that it starts

`scripts/check_app_starts.py` starts a program, checks that it is still running
after a number of seconds, keeps a screenshot, then stops it:

```sh
xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 scripts/check_app_starts.py --seconds 15 --screenshot shots/starts.png \
  -- dist/Fluidcraft-<version>-x86_64.AppImage
```

Without a graphics card the app draws with Mesa's CPU drivers
(`mesa-vulkan-drivers`, `libgl1-mesa-dri`). Without FUSE, set
`APPIMAGE_EXTRACT_AND_RUN=1` to run the AppImage without mounting it.
