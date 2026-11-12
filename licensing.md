# Licensing & Copyright Compliance

Fluidcraft is built to never breach a third-party's copyright. This document
states the binding rules for everything the project references or uses.

## Every dependency must fall into one of these categories

1. **Open source** under a permissive or copyleft license we comply with
   (e.g. MIT, Apache-2.0, BSD-3, GPL/LGPL with proper attribution/relinking).
2. **Public domain / copyright-free** (CC0, unlicensed public-domain data).
3. **Fair use** — only small, transformative excerpts with a documented legal
   basis; never whole files or functional substitutes.

> **Runtime-dependency rule (ISSUE-9).** A crate or library that is compiled
> into or linked with Fluidcraft's binary is a *functional dependency*, not an
> excerpt, so it **must** fall under category 1 (open source) or 2 (public
> domain). "Fair use" (category 3) can never justify a whole runtime
> dependency. The canonical dependency lock is [`Cargo.lock`](Cargo.lock) (the
> pinned, reproducible set of crates); [`LICENSES/DEPENDENCIES.md`](LICENSES/DEPENDENCIES.md)
> is the per-crate license manifest. Add a crate to this manifest and confirm it
> is category 1 or 2 *before* using it.

See [`LICENSES/DEPENDENCIES.md`](LICENSES/DEPENDENCIES.md) for the per-crate and
per-tool license manifest.

## Do / Don't

| Do | Don't |
|---|---|
| Use OpenFOAM, OpenCASCADE/OCCT, FreeCAD, cadquery, VTK, Qt, WGPU, Bevy, etc. | Copy/port proprietary CFD code, meshes, geometry, or binaries |
| Follow open import standards (STEP/IGES per ISO) via open readers | Ship or bundle any proprietary file formats/readers |
| Keep a `LICENSES/` file listing every third-party dependency + license | |
| Attribute open-source components per their licenses | Reproduce copyrighted UI, icons, logos, or docs |

## OpenFOAM note

OpenFOAM is distributed under **GPL-v3** (GNU General Public License). Using it
as a subprocess library is permitted, but GPL obligations (relinking/attribution,
and considerations around combining) apply — confirm with legal counsel before
distribution. Prefer invoking it as an external process (which this architecture
already does) and keep Fluidcraft's own source under a permissive license (MIT)
where legally sound.

## Action items

- Add `LICENSES/` documenting every third-party crate/tool and its license.
- Add a top-level `LICENSE` (MIT) for Fluidcraft's own code.
- Before shipping, run a dependency-license audit (`cargo audit`, `cargo about`,
  or equivalent) and get a legal sign-off on the GPL (OpenFOAM) interaction.

## solidcore / solidcraft — explicit authorization & obligations

Fluidcraft's geometry import depends on the **solidcore** kernel and the
**solidcraft** CLI app (a Rust port of NVIDIA's SMLib B-rep kernel), consumed as
an external `solidcraft-cli` subprocess. These are covered by:

1. **Permissive licenses** — solidcore/solidcraft are distributed under
   **Apache-2.0** (with copyright held by NVIDIA Corporation & affiliates), plus
   **MIT**-licensed components (e.g. `crates/ssi`). Fluidcraft complies with
   their attribution/redistribution terms.
2. **Explicit grant** — **tangency-labs** (the upstream maintainer of
   `tangency-labs/solidcore` and `tangency-labs/solidcraft`) has granted
   Fluidcraft explicit permission to use **any and all** of solidcore's and
   solidcraft's work.

**Stay-linked obligation (binding):** to avoid an orphaned fork, Fluidcraft
keeps its local solidcore/solidcraft working copies current with the
`tangency-labs` upstream (`git fetch origin` + merge `origin/main`). See
`LICENSES/DEPENDENCIES.md` ("Upstream Sync"). An un-updated fork is a
compliance risk and must be reconciled with upstream. This is a **development-sync**
requirement; a **released** `solidcraft-cli` is built from a specific, reviewed
commit (see the dev-sync vs. release-pin note in `LICENSES/DEPENDENCIES.md`), so
reproducibility is preserved even while the working copies track upstream.
