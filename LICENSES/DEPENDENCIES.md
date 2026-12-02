# Third-Party Dependencies & Licenses

Fluidcraft's own code is licensed under the [Apache License, Version 2.0](../LICENSE).

This file documents the licenses of third-party dependencies used by the
project. A dependency must be open source, public domain, or — for small,
transformative **excerpts and tools only** — used under fair use. Compiled or
linked **runtime dependencies** are functional, not excerpts, and must be open
source or public domain, except the separately licensed SolidCraft interface
components below (see the runtime-dependency rule in
[../licensing.md](../licensing.md)). The tables below are the per-dependency
manifest; see [../licensing.md](../licensing.md) for the binding rules.

## Runtime Dependencies

> These are the seven **direct** runtime dependencies. Versions shown are the
> **major version required** in [`Cargo.toml`](../Cargo.toml); the **exact pinned
> versions** of these crates and their entire transitive dependency tree live in
> the committed [`Cargo.lock`](../Cargo.lock).

| Crate | Version | License | Notes |
|---|---|---|---|
| `tokio` | 1 | MIT / Apache-2.0 | Async runtime |
| `clap` | 4 | MIT / Apache-2.0 | CLI parsing |
| `serde` | 1 | MIT OR Apache-2.0 | Serialization; [locked 1.0.229 manifest](https://github.com/serde-rs/serde/blob/v1.0.229/serde/Cargo.toml) |
| `serde_json` | 1 | MIT / Apache-2.0 | JSON parsing |
| `anyhow` | 1 | Apache-2.0 | Error handling |
| `thiserror` | 2 | MIT / Apache-2.0 | Error derive |

Additional direct runtime dependency: libc 0.2.191, MIT OR Apache-2.0 (verified registry manifest), for Unix process-group signalling.

## Native application display dependencies

These dependencies are enabled by the Cargo `gui` feature. Their optional Cargo
flags are build configuration, not a designation of the primary frontend as optional.

| Component | Exact pin | Terms / evidence |
|---|---|---|
| eframe | 0.37.0, patched to the SolidCraft revision below | MIT OR Apache-2.0; vendor/egui manifest (see the egui patch set row) |
| solidcraft-ui-kit, solidcraft-look, solidcraft-theme | eb7932b7ff6b622c20181bdb9e089c1daa2e7373 | LICENSE-BRAND; the written permission section 3 requires is held (see licensing.md, SolidCraft interface components) |
| egui 0.37.0 patch set: ecolor, eframe, egui, egui-wgpu, egui-winit, egui_glow, emath, epaint, epaint_default_fonts | same SolidCraft revision; 0.37.0 | MIT OR Apache-2.0 (vendor/egui workspace manifest, LICENSE-MIT, LICENSE-APACHE); epaint_default_fonts adds OFL-1.1 and Ubuntu-font-1.0 for its font files |
| winit patch | same SolidCraft revision; 0.30.13 | Apache-2.0; exact vendor/winit/Cargo.toml and upstream license |
| solidcraft-viewport-gpu, solidcraft-ui-registry, solidcraft-color, solidcraft-ui-text, solidcraft-viewport, solidcraft-viewport-egui | same SolidCraft revision; 0.45.0 | MIT OR Apache-2.0; exact component manifests inherit the pinned root workspace license |
| solidcore, solidcore-tess, solidcore-record, solidcore-convert | same SolidCraft revision; 1.0.1, 0.1.0, 0.1.0, 0.1.0 respectively | Apache-2.0; exact component manifests inherit solidcore/Cargo.toml workspace license, with solidcore/LICENSE retained upstream |
| solidcraft-space-mouse | same SolidCraft revision | MIT OR Apache-2.0; the crate manifest inherits the pinned root workspace license (see the 3D mouse calibration model section below) |
| IBM Plex Mono and Sans fonts brought by solidcraft-look | same SolidCraft revision | SIL OFL 1.1; upstream crates/look/fonts/*/OFL.txt and ATTRIBUTION.md |
| Discord and Ko-fi symbols in solidcraft-look's compiled icon table (flat/discord.svg, flat/kofi.svg) | same SolidCraft revision | Third-party trademarks under the Discord and Ko-fi brand terms per upstream ATTRIBUTION.md; not LICENSE-BRAND, MIT or Apache-2.0. Embedded in the GUI binary by solidcraft-look; Fluidcraft never shows them. Owner decision: they are not used anywhere in Fluidcraft (no screen, link or menu). |

solidcraft-ui-text and solidcraft-ui-registry are also direct dependencies of the `gui`
feature: Fluidcraft gives the kit's Preferences window its own English messages through the
first, and finds the window's footer buttons (so Enter presses them) through the second.

The pinned NOTICE, LICENSE-BRAND and ATTRIBUTION.md are linked in
[component provenance](../docs/gui.md#third-party-provenance). Distribution requires
complete transitive licenses, notices and compliance with applicable permission
conditions; Cargo.lock records versions, not license clearance.

## 3D mouse socket reader (#210, #226)

The reader of spacenavd's Unix socket in `src/bin/gui/spnav.rs` is ported
from SolidCraft's spacenavd backend
(`apps/solidcraft/src/space_mouse/spacenavd.rs`) at the same pinned
SolidCraft revision as the display dependencies above
(eb7932b7ff6b622c20181bdb9e089c1daa2e7373): MIT OR Apache-2.0 (SolidCraft's
workspace licence; upstream https://github.com/tangency-labs/solidcraft).
Fluidcraft adapts it: the decoded motion feeds Fluidcraft's own `Sample`
stream rather than SolidCraft's axes, and button records feed the modifier
handling (#229): a configurable button swaps pan and orbit while held, or
triggers Fit on press. The socket is plain file I/O, so no library is
loaded, linked or bundled and no udev rule is needed — spacenavd is what has
access to the device. Without spacenavd running, the 3D mouse does nothing;
neither the AppImage nor the tarball needs libspnav, and the Arch package no
longer lists it.

## 3D mouse calibration model (#227)

The calibration applied to the 3D mouse sample stream is SolidCraft's
`solidcraft-space-mouse` crate (`crates/space-mouse` in the SolidCraft
repository), a direct dependency of the `gui` feature at the same pinned
SolidCraft revision as the display dependencies above
(eb7932b7ff6b622c20181bdb9e089c1daa2e7373): MIT OR Apache-2.0 (SolidCraft's
workspace licence; the crate manifest inherits it). Its `serde` feature
saves each device's calibration with the app's preferences. Fluidcraft
adapts it: the calibrated reading feeds Fluidcraft's own `Sample` stream
rather than SolidCraft's axes, and the settle filter runs only on a device
that returns to center. The Calibrate… flow (#228) also mirrors SolidCraft's
guided calibration window: the step sequence, stages and settle/rest timing
are the crate's `Wizard` state machine, and the window's flow (the kind
question, the per-step prompts, the live raw reading, the dead-zone slider,
back/skip/start-over, and the problems shown rather than swallowed) follows
SolidCraft's calibration window, presented in Fluidcraft's own dialog and
preferences framework.

## Code adapted from SolidCraft

`src/signing.rs` (GnuPG calls for signed cases, #120) follows SolidCraft's
`crates/engine/src/gpg.rs` at revision a7468ec4fd83c877b003b993fa6f9e9302fc58fc, licensed
MIT OR Apache-2.0 (the SolidCraft workspace manifest); Fluidcraft uses it under Apache-2.0.
`src/bin/gui/preferences/settings.rs` follows its `crates/ui-egui/src/prefs.rs` the same way.

## Native application folder picker (`gui` feature)

`rfd` 0.17.2 is MIT licensed (verified exact-version registry manifest and LICENSE).
It provides native asynchronous folder selection, as in the pinned SolidCraft application.
Linux uses the XDG desktop portal with rfd's Zenity fallback; neither desktop service
is bundled. Cargo.lock pins its transitive dependencies; distribution still requires
the full license/notice audit described below.

## Export video's GIF writer (`gui` feature, #143)

Exact registry manifests and licence files in the published crates inspected before use.
All are pure Rust, compiled into the GUI; none has a build script or C code.

| Crate | Exact pin | License | Notes |
|---|---|---|---|
| `gif` | 0.14.2 | MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`) | Writes the GIF file Export video saves; [registry](https://crates.io/crates/gif/0.14.2), [upstream](https://github.com/image-rs/image-gif) |
| `color_quant` | 1.1.0 | MIT (`LICENSE`) | gif's default feature: picks each picture's 256 colours |
| `weezl` | 0.1.12 | MIT OR Apache-2.0 | gif's LZW compression; already in Cargo.lock through png |

GIF's LZW compression was patented; those patents expired in 2003 (United States) and
2004 (Europe and Japan).

## Export video's MP4 writer (`gui` feature, #143)

MP4 files hold AV1 video (licensing.md, Video export). Exact registry manifests and the
licence files in the published crates (`~/.cargo/registry` copies of the pinned versions)
were read before use. All are Rust, compiled into the GUI; rav1e's `asm` feature also
assembles its own x86_64 assembly with NASM at build time (a build tool, not shipped).
The compiled set is `cargo tree --features gui -e normal,build` after the change; the
crates added to Cargo.lock but not compiled are listed last.

| Crate | Exact pin | License (files in the crate) | Notes |
|---|---|---|---|
| `rav1e` | 0.8.1 | BSD-2-Clause (`LICENSE`) and the AOMedia Patent License 1.0 (`PATENTS`) | The AV1 encoder; [registry](https://crates.io/crates/rav1e/0.8.1), [upstream](https://github.com/xiph/rav1e). Features `threading`, `asm` only |
| `muxide` | 0.5.0 | MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`) | Writes the MP4 file; [registry](https://crates.io/crates/muxide/0.5.0). Default features off (no command-line program) |
| `v_frame` | 0.3.9 | BSD-2-Clause (`LICENSE`) | rav1e's picture planes |
| `av1-grain` | 0.2.5 | BSD-2-Clause (`LICENSE`) | rav1e's film grain tables (unused by Fluidcraft's settings) |
| `av-scenechange` | 0.14.1 | MIT (`LICENSE`) | rav1e's scene-change detection |
| `y4m` | 0.8.0 | MIT (`LICENSE`) | through av-scenechange |
| `aligned` | 0.4.3 | MIT OR Apache-2.0 | |
| `aligned-vec` | 0.6.4 | MIT (`LICENSE`) | |
| `as-slice` | 0.2.1 | MIT OR Apache-2.0 | |
| `arg_enum_proc_macro` | 0.3.4 | MIT (`LICENSE`) | build time (procedural macro) |
| `bitstream-io` | 4.10.0 | MIT OR Apache-2.0 (manifest `MIT/Apache-2.0`) | |
| `equator`, `equator-macro` | 0.4.2 | MIT (`LICENSE`) | |
| `itertools` | 0.14.0 | MIT OR Apache-2.0 | |
| `maybe-rayon` | 0.1.1 | MIT (`LICENSE`) | |
| `new_debug_unreachable` | 1.0.6 | MIT (`LICENSE-MIT`) | |
| `no_std_io2` | 0.9.4 | Apache-2.0 OR MIT | |
| `noop_proc_macro` | 0.3.0 | MIT (`LICENSE`) | build time (procedural macro) |
| `num-bigint`, `num-integer`, `num-rational` | 0.4.8, 0.1.47, 0.4.2 | MIT OR Apache-2.0 | |
| `num-derive` | 0.4.2 | MIT OR Apache-2.0 | build time (procedural macro) |
| `paste`, `pastey` | 1.0.15, 0.1.1 | MIT OR Apache-2.0 | build time (procedural macros) |
| `profiling-procmacros` | 1.0.18 | MIT OR Apache-2.0 (manifest; the crate has no licence file, upstream [profiling](https://github.com/aclysma/profiling) has both) | build time (procedural macro) |
| `simd_helpers` | 0.1.1 | MIT (`LICENSE`, `THIRD_PARTY_NOTICES.md`: no third-party code) | build time (procedural macro) |
| `stable_deref_trait` | 1.2.1 | MIT OR Apache-2.0 | |
| `built` | 0.8.1 | MIT (`LICENSE`) | rav1e's build script |
| `nasm-rs` | 0.3.2 | MIT OR Apache-2.0 | rav1e's build script: runs NASM |

In Cargo.lock but not compiled (optional features of the crates above): `arbitrary` 1.5.0,
`libfuzzer-sys` 0.4.13 ((MIT OR Apache-2.0) AND NCSA), `interpolate_name` 0.2.4 (MIT),
`rand` 0.9.5, `rand_chacha` 0.9.0, `rand_core` 0.9.5 and `ppv-lite86` 0.2.21
(MIT OR Apache-2.0).

Shipped notices: the BSD 2-Clause licences of rav1e, v_frame and av1-grain are
reproduced in [rav1e.txt](rav1e.txt), and the AOMedia Patent License 1.0, which section
1.2.1 requires with every binary distribution, in
[AOMedia-Patent-License-1.0.txt](AOMedia-Patent-License-1.0.txt) (rav1e's `PATENTS`, the
same text converted from Windows-1252 to UTF-8: only its curly quotes' bytes differ). Both are in `LICENSES/`, which the AppImage and the binary archive carry
(packaging/linux/README.md).

Test only (`[dev-dependencies]`, never shipped): `rav1d` 1.1.0, BSD-2-Clause (`COPYING`),
an AV1 decoder the tests read exported MP4 files back with; default features off
(8-bit only, no assembly). It adds to Cargo.lock, for the tests only: `assert_matches`
1.5.0, `atomig` 0.4.3 and `atomig-macro` 0.4.0 (MIT OR Apache-2.0), `byteorder` 1.5.1
(Unlicense OR MIT), `raw-cpuid` 11.6.0, `strum` 0.26.3 and `strum_macros` 0.26.4 (MIT),
`to_method` 1.1.0 (CC0-1.0), `zerocopy` and `zerocopy-derive` 0.7.35
(BSD-2-Clause OR Apache-2.0 OR MIT).

## External Tools (not bundled)

| Tool | License | Used as |
|---|---|---|
| OpenFOAM | GPL-v3 | External subprocess (no FFI, no linking) |
| ParaView | BSD-3-Clause | Post-processing (optional) |
| solidcore / solidcraft | Exact-revision component review required; see below | Geometry STEP→STL conversion via the `solidcraft-cli` binary |

> **Note:** OpenFOAM is GPL-v3. It is invoked as an external subprocess, so it
> is not statically or dynamically linked into Fluidcraft's binary. Fluidcraft's
> own source is Apache-2.0 only. Confirm distribution implications with legal counsel
> before shipping.

### solidcore / solidcraft (geometry tooling)

The geometry conversion path invokes an external solidcraft-cli executable.
The native application build separately compiles a transitive kernel chain:
solidcraft-ui-kit → solidcraft-viewport-gpu → solidcore-tess → solidcore.
The pinned component manifests and their workspace license inheritance were
reviewed for before-use eligibility: the kernel and patches are open-source
category 1, not covered by the interface exception or justified as fair use.
Full notice collection and distribution-obligation review remain release gates;
external conversion does not mean the GUI is kernel-free.
Discovery order is `--solidcraft`, `FLUIDCRAFT_SOLIDCRAFT`, then PATH.
See [licensing evidence and policy](../licensing.md#solidcore--solidcraft--evidence-and-development-policy).

Current upstream license headings are not a complete component inventory. Any
future bundling, direct linking or asset reuse needs exact-revision license and
notice review. No unrestricted special grant is evidenced in this repository.

## Linux packaging tools

The Linux release files are built by these tools (packaging/linux/README.md). They
are not compiled into or linked with Fluidcraft's programs. cargo-packager
downloads its AppImage tools at build time; only the AppImage runtime and `AppRun`
end up inside the shipped AppImage, next to Fluidcraft's own files.

| Tool | Exact pin | License | In the shipped AppImage |
|---|---|---|---|
| cargo-packager | 0.11.8 (crates.io) | Apache-2.0 OR MIT (registry manifest of 0.11.8) | No: build tool, installed with `cargo install --locked` |
| linuxdeploy | the `linuxdeploy` release of tauri-apps/binary-releases, which cargo-packager 0.11.8 downloads | MIT ([linuxdeploy LICENSE](https://github.com/linuxdeploy/linuxdeploy/blob/master/LICENSE)) | No: build tool |
| linuxdeploy-plugin-appimage, with appimagetool | its `continuous` release, which cargo-packager 0.11.8 downloads; not pinned | MIT ([plugin](https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/blob/master/LICENSE), [appimagetool](https://github.com/AppImage/appimagetool/blob/main/LICENSE)) | No: build tool |
| AppImage type 2 runtime | the one appimagetool embeds at build time | MIT ([type2-runtime LICENSE](https://github.com/AppImage/type2-runtime/blob/main/LICENSE)); it is statically linked with libfuse and squashfuse, whose terms are part of the release review below | Yes: the start of the AppImage file |
| AppRun | the `apprun-old` release of tauri-apps/binary-releases (a copy of AppImageKit's AppRun) | MIT ([AppImageKit LICENSE](https://github.com/AppImage/AppImageKit/blob/main/LICENSE)) | Yes: `AppRun` |

Release gate: the runtime and `AppRun` are not pinned by cargo-packager and are
distributed in every AppImage. Before the first release, record the exact runtime
build in the release files, collect its notices (including the statically linked
libraries) and review their distribution obligations.

## How to add a dependency

When adding a crate, update this table with its version and license, and confirm
it falls under an acceptable category above. A crate compiled into or linked with
Fluidcraft's binary is a runtime dependency and must be category 1 (open source)
or 2 (public domain) — never category 3 (fair use), except the explicit
separately licensed interface components documented above. Run `cargo about` (or
equivalent) before release to audit all licenses.

## Upstream Sync (solidcore / solidcraft)

Development policy is to keep working copies aligned with reviewed upstream
changes, rather than maintain an orphaned fork. This is project policy, not a
license obligation inferred from permissive licenses. Historical sync receipts
are not statements of current state.

Fetch and inspect changes before merging or rebuilding; preserve unrelated work.
For a release, freeze the exact source revision, retain its license/notice
inventory, rebuild and reverify geometry export. Moving branches and a version
banner alone do not establish binary provenance or rights clearance.

## Fluid-table generation tooling

CoolProp 7.2.0 (MIT) generates the committed SI density/viscosity tables.
It is not linked into Fluidcraft and is not a runtime dependency. Retained notice:
[CoolProp.txt](CoolProp.txt). Exact generator revision, backend and references appear
in each table; see [fluid documentation](../docs/fluids.md). Generated data does not
redistribute manufacturer documents or a NIST compilation. Reproduction requires
an isolated Python environment with CoolProp==7.2.0; no automatic library updates.

## Default solid table

`data/solids/default-solids.json` is generated by `scripts/generate_solid_table.py`
(standard-library Python only) from the agreed table in
[docs/materials/default-solids.md](../docs/materials/default-solids.md). Each value
keeps the key letter of its source; the sources and their terms are listed in that
document (US government works and reports, and Wikidata CC0 values marked for a
cross-check). The table is compiled into the GUI's Default material library and
copied into a study's Local copy, with the citation of each source it uses. Release
gates, not yet met: ship NIST's public-domain notice for the values keyed N (as the
document requires; its exact text is to be taken from NIST and recorded here), and
cross-check the values marked "check" before release.

## Native accessibility bridge

Enabling eframe/accesskit connects the standalone GUI to native accessibility APIs.
These added locked packages have the following registry-manifest licenses;
complete distribution notices remain a release gate.

| Crate | Version | License |
|---|---|---|
| accesskit_atspi_common | 0.21.1 | MIT OR Apache-2.0 |
| accesskit_consumer | 0.39.2 | MIT OR Apache-2.0 |
| accesskit_ios | 0.2.2 | MIT OR Apache-2.0 |
| accesskit_macos | 0.27.2 | MIT OR Apache-2.0 |
| accesskit_unix | 0.24.1 | MIT OR Apache-2.0 |
| accesskit_windows | 0.35.2 | MIT OR Apache-2.0 |
| accesskit_winit | 0.34.2 | Apache-2.0 |
| async-broadcast | 0.7.2 | MIT OR Apache-2.0 |
| async-channel | 2.5.0 | Apache-2.0 OR MIT |
| async-executor | 1.14.1 | Apache-2.0 OR MIT |
| async-io | 2.6.0 | Apache-2.0 OR MIT |
| async-lock | 3.5.0 | Apache-2.0 OR MIT |
| async-process | 2.5.0 | Apache-2.0 OR MIT |
| async-recursion | 1.2.0 | MIT OR Apache-2.0 |
| async-signal | 0.2.14 | Apache-2.0 OR MIT |
| async-task | 4.7.1 | Apache-2.0 OR MIT |
| async-trait | 0.1.92 | MIT OR Apache-2.0 |
| atspi | 0.29.0 | Apache-2.0 OR MIT |
| atspi-common | 0.13.0 | Apache-2.0 OR MIT |
| atspi-proxies | 0.13.0 | Apache-2.0 OR MIT |
| blocking | 1.7.0 | Apache-2.0 OR MIT |
| endi | 1.1.1 | MIT |
| enumflags2 | 0.7.12 | MIT OR Apache-2.0 |
| enumflags2_derive | 0.7.12 | MIT OR Apache-2.0 |
| event-listener | 5.4.2 | Apache-2.0 OR MIT |
| event-listener-strategy | 0.5.4 | Apache-2.0 OR MIT |
| fastrand | 2.5.0 | Apache-2.0 OR MIT |
| futures-io | 0.3.34 | MIT OR Apache-2.0 |
| futures-lite | 2.6.1 | Apache-2.0 OR MIT |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 |
| hex | 0.4.3 | MIT OR Apache-2.0 |
| memoffset | 0.9.1 | MIT |
| ordered-stream | 0.2.0 | MIT OR Apache-2.0 |
| parking | 2.2.1 | Apache-2.0 OR MIT |
| phf | 0.14.0 | MIT |
| phf_generator | 0.14.0 | MIT |
| phf_macros | 0.14.0 | MIT |
| phf_shared | 0.14.0 | MIT |
| piper | 0.2.5 | MIT OR Apache-2.0 |
| serde_repr | 0.1.21 | MIT OR Apache-2.0 |
| siphasher | 1.0.4 | MIT OR Apache-2.0 |
| tempfile | 3.27.0 | MIT OR Apache-2.0 |
| tracing-attributes | 0.1.31 | MIT |
| uds_windows | 1.2.1 | MIT |
| zbus | 5.19.0 | MIT |
| zbus-lockstep | 0.5.2 | MIT |
| zbus-lockstep-macros | 0.5.2 | MIT |
| zbus_macros | 5.19.0 | MIT |
| zbus_names | 4.3.5 | MIT |
| zbus_xml | 5.2.1 | MIT |
| zcheapstr | 1.2.0 | MIT |
| zvariant | 5.15.1 | MIT |
| zvariant_derive | 5.15.1 | MIT |
| zvariant_utils | 4.2.0 | MIT |
## Native document storage and benchmark

Exact registry manifests inspected before use: rusqlite 0.42.0 (MIT),
flate2 1.1.11, sha2 0.11.1 and tempfile 3.27.0 (MIT OR Apache-2.0).
The bundled SQLite engine is public domain; libsqlite3-sys retains its MIT wrapper.
zip 9.5.1 (MIT) is a development-only format comparison dependency.
Cargo.lock records transitive versions; distribution notice review remains required.

## Update signatures (Check for updates, #107)

Exact registry manifests and LICENSE files inspected before use (docs/adr/0019):

| Crate | Exact pin | License | Notes |
|---|---|---|---|
| `aws-lc-rs` | 1.19.0 | ISC AND (Apache-2.0 OR ISC) | Verifies the update manifest's ML-DSA-87 signature (`signature::ML_DSA_87`). Built with `default-features = false, features = ["aws-lc-sys"]` (non-FIPS; needs only a C compiler on Linux, no CMake, Go or bindgen) |
| `aws-lc-sys` | 0.47.0 | ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0) | AWS-LC, the C library aws-lc-rs wraps (a fork of BoringSSL, itself a fork of OpenSSL); its LICENSE lists each part's terms |
| `semver` | 1.0.28 | MIT OR Apache-2.0 | Compares the signed version with the running one; already in Cargo.lock through other crates |
| `cmake` | 0.1.58 | MIT OR Apache-2.0 | Build dependency of aws-lc-sys (not linked) |
| `dunce` | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 | Build dependency of aws-lc-sys (not linked) |
| `fs_extra` | 1.3.0 | MIT | Build dependency of aws-lc-sys (not linked) |

The manifest is signed by the release scripts (`scripts/update_manifest.py`) with
OpenSSL 3.5 or newer (Apache-2.0), an external tool on the maintainer's machine and in
CI; it is not bundled. The app downloads the manifest with the system `curl`, as it
downloads Example packs.

## Solver setup (Set up solver on Ubuntu, #108)

| Item | Source | Terms | Used as |
|---|---|---|---|
| openfoam.org's repository signing key (`data/openfoam-org.asc`) | `https://dl.openfoam.org/gpg.key`, fingerprint `678184F120A87A475F6569726C0DAC728B29D817` | A public key: data, not a program; published by the OpenFOAM Foundation for adding its repository | Written into the apt package source that Set up solver adds, so apt trusts it for openfoam.org's repository only |
| `openfoam14` (pack 20261008) | openfoam.org's apt repository | GPL-v3 | Installed on the user's computer by apt from openfoam.org; not bundled or redistributed (docs/adr/0018) |

The setup runs the system's own tools (`pkexec` from polkit, `apt-get`, `apt-mark`,
`dpkg-query`); none is bundled. No new crate.

## Arch packaging (Set up solver on Arch #112, fluidcraft-bin #113)

Licences as archlinux.org's package pages give them (its package search API, read
2026-12-04). Arch packages are not pinned: pacman installs the repository's current
build; the versions are the ones current on that date. None of them is bundled with
Fluidcraft or redistributed by the project.

| Item | Source | Licence | Used as |
|---|---|---|---|
| `openfoam14-bin` 14.20261008-1 (`packaging/aur/openfoam14-bin`) | Fluidcraft's own recipe, also submitted to the AUR. It repackages openfoam.org's `openfoam14_20261008_amd64.deb` from `https://dl.openfoam.org/ubuntu/dists/resolute/main/binary-amd64/`, SHA-256 pinned in the recipe (`a8f00077c7b14054cce2689eb91cdcfb7f7497045b88cc91568fb173dd55fba7`, the SHA-256 openfoam.org's signed package index gives) | GPL-3.0-or-later (OpenFOAM 14's source headers: "version 3 of the License, or (at your option) any later version"; the recipe's `license`) | Built and installed on the user's computer by Set up solver from the recipe built into Fluidcraft; the project never publishes the package's files |
| `bash` 5.3.20-1 | Arch core | GPL-3.0-or-later | Solver dependency (recipe `depends`), installed by pacman |
| `glibc` 2.44+r78-1 | Arch core | GPL-2.0-or-later, LGPL-2.1-or-later | Solver and fluidcraft-bin dependency |
| `gcc-libs` 16.2.1+r23-1 | Arch core | GFDL-1.3-or-later, GPL-3.0-or-later WITH GCC-exception-3.1 | Solver and fluidcraft-bin dependency |
| `libgomp` 16.2.1+r23-1 | Arch core (from `gcc`) | GFDL-1.3-or-later, GPL-3.0-or-later WITH GCC-exception-3.1 | Solver dependency |
| `zlib` 1.4-1 | Arch core | Zlib | Solver dependency |
| `openmpi` 5.0.11-2 | Arch extra | BSD-3-Clause AND LicenseRef-MPICH | Solver dependency (the Ubuntu 26.04 build links Open MPI 5) |
| `scotch` 7.0.17-1 | Arch extra | CECILL-C | Solver dependency |
| `pacman` (with `makepkg`) 7.1.0.r9-4 | Arch core | GPL-2.0-or-later | The system's own tools: `makepkg` builds the solver package, `pacman` installs it and its libraries |
| `util-linux` (with `setpriv`) 2.42.4-1 | Arch core | BSD-2-Clause, BSD-3-Clause, BSD-4-Clause-UC, GPL-2.0-only, GPL-2.0-or-later, GPL-3.0-or-later, ISC, LGPL-2.1-or-later, LicenseRef-PublicDomain (per file) | The system's `setpriv` runs makepkg as `nobody` |
| `fakeroot` 1.37.2-1 | Arch core | GPL-3.0-or-later | Build tool makepkg needs; installed for the build and removed again if the setup installed it |
| `fluidcraft-bin` (`packaging/aur/fluidcraft-bin`) | Fluidcraft's own recipe for the AUR; it packages the release's binary archive `fluidcraft-<version>-x86_64.tar.gz`, SHA-256 from the release's `SHA256SUMS` (`scripts/aur_package.py`) | Apache-2.0 (the recipe's `license`, Cargo.toml); the third-party terms of what the programs contain are this file and `LICENSES/`, installed under `/usr/share/licenses/fluidcraft-bin` | The AUR package of Fluidcraft's own programs |
| `libx11` 1.8.14-1 | Arch extra | MIT AND X11 | fluidcraft-bin dependency (loaded by the GUI on X11) |
| `libxcursor` 1.2.3-1 | Arch extra | HPND-sell-variant | fluidcraft-bin dependency |
| `libxi` 1.8.4-1 | Arch extra | MIT, MIT-open-group, SMLNJ | fluidcraft-bin dependency |
| `libxkbcommon`, `libxkbcommon-x11` 1.13.2-1 | Arch extra | MIT | fluidcraft-bin dependencies |
| `wayland` 1.26.0-1 | Arch extra | MIT | fluidcraft-bin dependency |
| `libglvnd` 1.7.0-3 | Arch extra | custom:BSD-like (as Arch lists it) | fluidcraft-bin dependency (EGL/GL) |
| `vulkan-icd-loader` 1.4.363.0-1 | Arch extra | Apache-2.0 | fluidcraft-bin dependency |
| `dbus` 1.16.4-1 | Arch core | AFL-2.1 OR GPL-2.0-or-later | fluidcraft-bin dependency (the file dialogs' portal) |
| `polkit` 128-1 | Arch extra | LGPL-2.0-or-later | fluidcraft-bin dependency (`pkexec` for Set up solver) |
| `hicolor-icon-theme` 0.18-1 | Arch extra | GPL-2.0-or-later | fluidcraft-bin dependency (the icon's folders) |
| `xdg-desktop-portal-impl` (optional; for example `xdg-desktop-portal-gtk` 1.15.3-2) | Arch extra | LGPL-2.0-or-later (`xdg-desktop-portal-gtk`; other providers have their own) | fluidcraft-bin optional dependency (file dialogs) |

## Install test tools (#111)

| Tool | Exact pin | License | Used as |
|---|---|---|---|
| `solidcraft-cli` (the STEP converter) | 0.54.1, upstream's `solidcraft-cli-0.54.1-linux-x86_64.tar.gz` from tangency-labs/solidcraft's v0.54.1 release, SHA-256 `1307018e1ff9d4b783f4e2b6bb3535dc55bc2e67484cfca24a7a05d1e07b77d2` (as in that release's `SHA256SUMS.txt`) | MIT OR Apache-2.0 (the archive's `NOTICE`, `LICENSE-MIT`, `LICENSE-APACHE`; dependencies in its `THIRD-PARTY-LICENSES.txt`) | Downloaded by the install test (`.github/workflows/package.yml`) to read the install test case's faces, and by the release workflow (`.github/workflows/release.yml`) to read the pipe example's; run as an external program, never bundled with or linked into Fluidcraft |
