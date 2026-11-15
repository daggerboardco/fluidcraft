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
| eframe | 0.37.0 | MIT OR Apache-2.0; exact registry manifest |
| solidcraft-ui-kit, solidcraft-look, solidcraft-theme | a7468ec4fd83c877b003b993fa6f9e9302fc58fc | LICENSE-BRAND; section 3 requires written permission for use in another application and distribution outside SolidCraft |
| egui-wgpu patch | same SolidCraft revision; 0.37.0 | MIT OR Apache-2.0; exact vendor/egui-wgpu/Cargo.toml and upstream licenses |
| winit patch | same SolidCraft revision; 0.30.13 | Apache-2.0; exact vendor/winit/Cargo.toml and upstream license |
| solidcraft-viewport-gpu, solidcraft-ui-registry | same SolidCraft revision; 0.41.0 | MIT OR Apache-2.0; exact component manifests inherit the pinned root workspace license |
| solidcore, solidcore-tess, solidcore-record | same SolidCraft revision; 1.0.1, 0.1.0, 0.1.0 respectively | Apache-2.0; exact component manifests inherit solidcore/Cargo.toml workspace license, with solidcore/LICENSE retained upstream |
| IBM Plex Mono and Sans fonts brought by solidcraft-look | same SolidCraft revision | SIL OFL 1.1; upstream crates/look/fonts/*/OFL.txt and ATTRIBUTION.md |

The pinned NOTICE, LICENSE-BRAND and ATTRIBUTION.md are linked in
[component provenance](../docs/gui.md#third-party-provenance). Distribution requires
complete transitive licenses, notices and compliance with applicable permission
conditions; Cargo.lock records versions, not license clearance.

## Native application folder picker (`gui` feature)

`rfd` 0.17.2 is MIT licensed (verified exact-version registry manifest and LICENSE).
It provides native asynchronous folder selection, as in the pinned SolidCraft application.
Linux uses the XDG desktop portal with rfd's Zenity fallback; neither desktop service
is bundled. Cargo.lock pins its transitive dependencies; distribution still requires
the full license/notice audit described below.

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

## Native document storage and benchmark

Exact registry manifests inspected before use: rusqlite 0.42.0 (MIT),
flate2 1.1.11, sha2 0.11.1 and tempfile 3.27.0 (MIT OR Apache-2.0).
The bundled SQLite engine is public domain; libsqlite3-sys retains its MIT wrapper.
zip 9.5.1 (MIT) is a development-only format comparison dependency.
Cargo.lock records transitive versions; distribution notice review remains required.
