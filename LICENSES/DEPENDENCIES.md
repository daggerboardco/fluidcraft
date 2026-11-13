# Third-Party Dependencies & Licenses

Fluidcraft's own code is licensed under the [MIT License](../LICENSE).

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
| `serde` | 1 | MIT / Apache-2.0 / BSD-3 | Serialization |
| `serde_json` | 1 | MIT / Apache-2.0 | JSON parsing |
| `anyhow` | 1 | Apache-2.0 | Error handling |
| `thiserror` | 2 | MIT / Apache-2.0 | Error derive |

Additional direct runtime dependency: libc 0.2.191, MIT OR Apache-2.0 (verified registry manifest), for Unix process-group signalling.

## External Tools (not bundled)

| Tool | License | Used as |
|---|---|---|
| OpenFOAM | GPL-v3 | External subprocess (no FFI, no linking) |
| ParaView | BSD-3-Clause | Post-processing (optional) |
| solidcore / solidcraft | Apache-2.0 (+ MIT components) | Geometry STEP→STL conversion via the `solidcraft-cli` binary |

> **Note:** OpenFOAM is GPL-v3. It is invoked as an external subprocess, so it
> is not statically or dynamically linked into Fluidcraft's binary. Fluidcraft's
> own source remains MIT. Confirm distribution implications with legal counsel
> before shipping.

### solidcore / solidcraft (geometry kernel)

Fluidcraft's STEP→STL geometry import ([`src/geometry.rs`](../src/geometry.rs))
shells out to the **`solidcraft-cli`** binary, which embeds the **solidcore**
kernel — a Rust port of NVIDIA's SMLib B-rep kernel (`usd-brep`).

| Component | License | Upstream | Role in Fluidcraft |
|---|---|---|---|
| solidcore (kernel) | Apache-2.0 (NVIDIA) with MIT components (`crates/ssi`) | `github.com/tangency-labs/solidcore` | B-rep geometry kernel, embedded in the CLI |
| solidcraft (CLI app) | Apache-2.0 | `github.com/tangency-labs/solidcraft` | Provides `solidcraft-cli`, invoked as a subprocess |

- **Usage:** Fluidcraft spawns `solidcraft-cli` as an external process (same
  pattern as OpenFOAM — no FFI, no linking). Discovery order: `--solidcraft`
  flag → `$FLUIDCRAFT_SOLIDCRAFT` → `$PATH`. See `src/geometry.rs`.
- **Future:** the longer-term goal is to link the `solidcore` Rust crate
  directly once it is published and stable (currently experimental 0.0.x).
- **Authorization:** tangency-labs has granted explicit permission to use any
  and all of solidcore/solidcraft's work, in addition to its permissive
  Apache-2.0/MIT licensing. See [licensing.md](licensing.md).
- **Stay-linked obligation:** to avoid an orphaned fork, these repos must be
  kept current with the `tangency-labs` upstream. See the "Upstream Sync"
  note below.

## How to add a dependency

When adding a crate, update this table with its version and license, and confirm
it falls under an acceptable category above. A crate compiled into or linked with
Fluidcraft's binary is a runtime dependency and must be category 1 (open source)
or 2 (public domain) — never category 3 (fair use). Run `cargo about` (or
equivalent) before release to audit all licenses.

## Upstream Sync (solidcore / solidcraft)

solidcore and solidcraft are maintained by **tangency-labs** and are consumed
here as **forks** that must stay linked to upstream:

- Upstream (`origin`): `github.com/tangency-labs/solidcore`, `github.com/tangency-labs/solidcraft`
- Local working copies: `LOCAL_HOME/Projects/solidcore`, `LOCAL_HOME/Projects/solidcraft`

**Why:** Fluidcraft depends on the `solidcraft-cli` binary. An un-updated fork
would drift from upstream bug fixes and license-relevant changes. We therefore
prefer to track upstream rather than diverge into an independent fork.

**Procedure (keep linked):** from each repo, run `git fetch origin` and merge
`origin/main` into the working branch, resolving conflicts before rebuilding
`solidcraft-cli`. **Current state (2026-11-06 16:40):** sync **completed** —
both forks fast-forwarded to upstream `tangency-labs` `origin/main` with 0/0
divergence (solidcore HEAD `d77c69f`, solidcraft HEAD `871014f`). Re-run the
procedure whenever upstream advances again.

**Dev-sync vs. release pin (reproducibility):** the working-copy forks above are
kept in development sync with `origin/main` for bug fixes and license-relevant
changes. A **released** `solidcraft-cli` binary, however, is built from a
**specific, reviewed commit** recorded in the release notes / build log — not
from whatever `origin/main` happens to be. Before promoting a dev-synced fork to
a release, freeze that commit, rebuild, re-verify STEP→STL output, and record the
exact HEAD. This keeps day-to-day sync flexible while every shipped artifact
remapes to a fixed, reproducible, license-reviewed pin.

## Fluid-table generation tooling

CoolProp 7.2.0 (MIT) generates the committed SI density/viscosity tables.
It is not linked into Fluidcraft and is not a runtime dependency. Retained notice:
[CoolProp.txt](CoolProp.txt). Exact generator revision, backend and references appear
in each table; see [fluid documentation](../docs/fluids.md). Generated data does not
redistribute manufacturer documents or a NIST compilation. Reproduction requires
an isolated Python environment with CoolProp==7.2.0; no automatic library updates.
