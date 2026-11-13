# Third-Party Dependencies & Licenses

Fluidcraft's own code is licensed under the [Apache License, Version 2.0](../LICENSE).

This file documents the licenses of third-party dependencies used by the
project. A dependency must be open source, public domain, or — for small,
transformative **excerpts and tools only** — used under fair use. Compiled or
linked **runtime dependencies** are functional, not excerpts, and must be open
source or public domain (see the runtime-dependency rule in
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

Fluidcraft invokes an external `solidcraft-cli` executable, not a linked kernel.
Discovery order is `--solidcraft`, `FLUIDCRAFT_SOLIDCRAFT`, then PATH.
See [licensing evidence and policy](../licensing.md#solidcore--solidcraft--evidence-and-development-policy).

Current upstream license headings are not a complete component inventory. Any
future bundling, direct linking or asset reuse needs exact-revision license and
notice review. No unrestricted special grant is evidenced in this repository.

## How to add a dependency

When adding a crate, update this table with its version and license, and confirm
it falls under an acceptable category above. A crate compiled into or linked with
Fluidcraft's binary is a runtime dependency and must be category 1 (open source)
or 2 (public domain) — never category 3 (fair use). Run `cargo about` (or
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
