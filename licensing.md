# Licensing & Copyright Compliance

Fluidcraft is built to never breach a third-party's copyright. This document
states the binding rules for everything the project references or uses.

## Fluidcraft license

Copyright (c) 2026 The Fluidcraft Authors.

Fluidcraft's own code and documentation are licensed under the
[Apache License, Version 2.0](LICENSE), SPDX identifier **Apache-2.0** only.
There is no MIT alternative for the current first-party project license.
Third-party components, notices and separately identified data retain their own
terms; this policy does not relicense them or clear trademarks or patents.
Previously distributed versions retain the permissions granted with those versions.

Contributors must have authority to submit their work under Apache-2.0; retain
applicable third-party attribution and identify any separately licensed material.
The owner's license selection is not an audit of every historical contribution.
Before distribution, verify contribution provenance and all required notices.

## SolidCraft interface components

The pinned SolidCraft UI kit, look and theme retain their
[LICENSE-BRAND](https://github.com/PapaEcho13/solidcraft/blob/eb7932b7ff6b622c20181bdb9e089c1daa2e7373/LICENSE-BRAND)
terms; they are not Apache-2.0 components. Section 3 requires the maintainers'
written permission for use in another application and distribution outside
SolidCraft. Third-party material keeps its own license, including SIL OFL 1.1
for IBM Plex fonts. See [component provenance](docs/gui.md#third-party-provenance).

**Permission held.** The project owner confirms that the SolidCraft maintainers
(tangency-labs) gave Fluidcraft written permission to use their work. That permission
was first recorded in this repository on 2026-11-06 as permission to use "any and all"
of solidcore's and SolidCraft's work, and it covers Fluidcraft's use of the UI kit, look
and theme. The owner holds the written permission; keep a copy with the project's
records before any public release. In return, Fluidcraft keeps its SolidCraft fork in
step with upstream tangency-labs/solidcraft.

**Third-party logos are not used.** solidcraft-look compiles Discord and Ko-fi symbols
into its icon table. Those are other companies' trademarks, outside LICENSE-BRAND, MIT
and Apache-2.0. Fluidcraft never displays them and must not add them to any screen,
link or menu (owner decision).

## Every other dependency must fall into one of these categories

1. **Open source** under a permissive or copyleft license we comply with
   (e.g. MIT, Apache-2.0, BSD-3, GPL/LGPL with proper attribution/relinking).
2. **Public domain / copyright-free** (CC0, unlicensed public-domain data).
3. **Fair use** — only small, transformative excerpts with a documented legal
   basis; never whole files or functional substitutes.

> **Runtime-dependency rule (ISSUE-9).** A crate or library that is compiled
> into or linked with Fluidcraft's binary is a *functional dependency*, not an
> excerpt, so it **must** fall under category 1 (open source) or 2 (public
> domain). "Fair use" (category 3) can never justify a whole runtime
> dependency. The SolidCraft interface components described above are separately
> governed by LICENSE-BRAND.
> The canonical dependency lock is [`Cargo.lock`](Cargo.lock) (the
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
already does) and keep Fluidcraft's own source under Apache-2.0
where legally sound.

## Action items

- Add `LICENSES/` documenting every third-party crate/tool and its license.
- Keep the top-level Apache-2.0 `LICENSE`, package metadata and first-party documentation consistent.
- Before shipping, collect exact-version dependency licenses and notices with
  `cargo about` (or equivalent), review exceptions and distribution obligations,
  and get legal sign-off on the GPL (OpenFOAM) interaction.
- Run `cargo audit` separately for RustSec vulnerability advisories; it is not
  license clearance. See the [upstream cargo-audit description](https://github.com/rustsec/rustsec/tree/main/cargo-audit).

## solidcore / solidcraft — evidence and development policy

Geometry conversion invokes an externally supplied `solidcraft-cli` binary;
this repository does not bundle that tool. A top-level license is not clearance
for every component, UI asset, trademark or distribution arrangement.

Current upstream sources identify [solidcore as Apache-2.0](https://github.com/tangency-labs/solidcore/blob/main/LICENSE)
and [SolidCraft workspace licensing as MIT OR Apache-2.0](https://github.com/tangency-labs/solidcraft/blob/main/Cargo.toml).
SolidCraft also publishes [separate brand/asset terms](https://github.com/tangency-labs/solidcraft/blob/main/LICENSE-BRAND).
These moving references are discovery sources, not evidence for a historical pin.
Before bundling, linking or adopting assets, record exact revisions, component
licenses/notices, distribution obligations and any applicable asset exclusions.

The tangency-labs permission is recorded under "SolidCraft interface components"
above. Keep the written permission itself with the project's records.

Keeping development copies synchronized with upstream remains project policy,
not a legal duty inferred from Apache-2.0 or MIT. Review upstream changes rather
than treating every update as automatically approved. Release builds must use a
specific reviewed, reproducible revision and repeat license review for that pin.
See [dependency records](LICENSES/DEPENDENCIES.md).
