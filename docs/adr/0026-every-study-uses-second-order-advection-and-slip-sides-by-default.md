# Every study uses second-order advection and Slip/Symmetry sides by default

A transient External flow study of vortex shedding behind a bluff body needed two hand edits to show any shedding at all. With the generated first-order (upwind) advection of velocity the vortices were smeared out, and with no-slip walls on the four sides of the **External volume** the wake stayed steady. Changing velocity to second-order (`linearUpwind` with the velocity gradient; its `bounded` form only for steady runs) and the sides to Slip/Symmetry gave a shedding wake. Established CFD tools also default new studies to a low-diffusion advection scheme, and ADR 0010 already says an External volume's outer faces start as Slip/Symmetry, never as walls; only the generated box had not followed it.

Every study, new or saved before this change, uses **second-order advection** of velocity and **Slip/Symmetry** on the External volume's four sides unless the study chooses otherwise. Run control left unset keeps today's generated values, so `controlDict` changes only when run control is set. First order and walls stay available: first order for a run that will not converge, a wall for a side that is a real wall (a ground plane, a tunnel). Turbulence fields keep first-order advection for robustness. Until the External volume is a part (#17) the choice is made per side group (lower, upper, sides) in the setup JSON; once it is a part, the sides are ordinary faces with Boundary conditions. (Amended by the owner on 2026-12-06, #182: the six faces take Boundary conditions before #17, in the app and in the setup JSON's `faces`; the side groups are read from older setups only.)

## Considered options

- **New studies only, saved studies kept at first order and walls** (as established tools do for advection, so a reported result never changes on its own): rejected by the owner on 2026-12-06. Fluidcraft has no users outside the project yet, so one behaviour everywhere is worth more than reproducing results nobody else holds.
- **Keep walls as the default for the generated box and start #17's part with Slip/Symmetry:** rejected; it would leave two defaults for one idea and keep a box that silently behaves like a wind tunnel, which ADR 0010 set out to avoid.
- **Second order for every field:** rejected for now; turbulence fields are where second order most often stops a run converging, and the vortices are carried by velocity.

## Consequences

- Solving a study saved before this change again gives different results (sharper vortices, no drag from the sides). Nothing in the study records the old choice, because it was never a choice.
- The generated `fvSchemes` and the sides' conditions change for every case, so tests that compare them with the old text change with them, and the old document fixture, which sets neither key, now opens with the new defaults; a new `current` fixture records them.
- With the faces taking Boundary conditions (#182), the outlet face is written as Internal flow's Pressure condition is: `pressureInletOutletVelocity` for velocity instead of zero gradient, so flow can come back in through it (docs/adr/0010). Solving an External flow study saved before #182 again gives different results for this reason too.
- Second order is verified on the examples before release: the pipe example and an external case solve to the same docs/verification.md thresholds as before (#161), or the default is reconsidered.
