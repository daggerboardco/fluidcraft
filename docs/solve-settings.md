# Solve settings

A Scenario's Solve settings belong to the Solve dialog (docs/adr/0013). Until that
dialog exists (#30), they are taken on the command line as JSON and saved in the
study's document; the dialog will give them their controls without a new format.

~~~sh
fluidcraft new case --solve-settings '{"advection":"first_order"}'
~~~

`--solve-settings` works with or without `--domain` or `--internal-flow`. A key left
out takes its default. A key or value the command doesn't know, a value of the wrong
type or a key given twice is refused before any file is written, with a message that
names it (for example ``Solve settings: unknown variant `third_order`, expected
`first_order` or `second_order` ``).

## Advection

How the solver carries the flow from cell to cell (CONTEXT.md, **Advection**):

| `advection` | Velocity's convection scheme (`div(phi,U)` in `system/fvSchemes`) |
|---|---|
| `second_order` (default) | `Gauss linearUpwind grad(U)`: linear upwind with the cell-limited velocity gradient |
| `first_order` | `Gauss upwind` |

Second order keeps vortices and shear layers sharp and is the default for every study,
including those saved before it existed (docs/adr/0026); first order smears them but
rarely diverges, so it is the fallback for a run that will not converge. It sets the
convection of velocity only: turbulence fields keep their own schemes (Internal flow's
k-omega SST keeps `Gauss limitedLinear 1` for `k` and `omega`; External flow is laminar
and has none). Every run Fluidcraft writes is transient (PIMPLE), so second order is
never written in its `bounded` form, which is for steady-state runs; it will be when
steady-state runs exist (#30).

Before #158 an External flow case was written with first-order (upwind) velocity
convection and an Internal flow case with second order. Solving a study saved before
it again gives different results for External flow, as the default changed
(docs/adr/0026).

## In the study's document

The document saves them in its setup as `solve_settings`, each setting only when it
differs from its default:

~~~json
"solve_settings": {"advection": "first_order"}
~~~

A document without it, or without one of its settings, takes the default. A setting
this build can't read (a key or a value a later build wrote) does not stop the document
opening: the setting keeps its default here, and the entry is saved again as it was.
Builds before #158 keep the whole `solve_settings` entry when they save. A case written
from the document, and written again after a setup change, takes the settings.
