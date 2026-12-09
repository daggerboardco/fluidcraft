# Solve settings

A Scenario's Solve settings are set in the **Solve dialog** (docs/adr/0013), and the
command line takes the same settings as JSON (`fluidcraft new --solve-settings`). Both
write the same `solve_settings` in the study's document and the same case files.

## The Solve dialog

Open it from the Solve row in the Design study tree (right-click → **Solve…**, Enter or
a double-click), the View toolbar's **Solve**, F8 (and F7 with the Solve branch
selected), the Ribbon's **Solve**, or the Solve branch's **Solve…** button. Each opens
the same dialog; none of them starts a run (#221). The dialog has one tab for
now, **Control**; Physics, steady runs, Continue from and convergence come with #30 and
#48.

**Control** holds the run control of a transient run, in seconds:

- **Fixed time step**: off, the run control is generated (see [Run control](#run-control)).
  On, the time step is fixed and the four fields below set the run.
- **Time step size** (s), **Stop time** (s), **Time steps to run** (empty: no limit;
  whichever limit is met first stops the run) and **Save interval**, in **s** or in
  **time steps**. They start at 0.001 s, 1 s, no limit and 0.01 s.
- Under them, as values are typed, the save-interval warning and the estimate that
  `fluidcraft new` prints (the disk estimate once the case is written). A value a run
  cannot use is refused there with the reason (``Run control: the stop time must be
  after the start (0 s)``), and Apply and Solve are unavailable until it is fixed;
  nothing is written.

**Solution control → Advection** offers **First order** and **Second order**, the
default (see [Advection](#advection)).

**Apply** records the named command **Edit solve settings** (docs/adr/0015): Undo and
Redo put the previous settings back and say what they are. **Solve** applies them,
closes the dialog and starts the run: the one control that does. It runs the readiness
checks first; when something is missing it starts nothing and lists what Solve needs under
the View toolbar's Solve. **Reset to defaults**
fills in the defaults (second order, Fixed time step off) for Apply. Each setting is
saved in the document only when it differs from its default
([In the study's document](#in-the-studys-document)). The keyboard and screen-reader
route is in docs/accessibility.md.

## On the command line

The same settings, as JSON:

~~~sh
fluidcraft new case --solve-settings '{"advection":"first_order"}'
~~~

## Advection

How the solver carries the flow from cell to cell (CONTEXT.md, **Advection**). In the app
it is the Solve dialog's **Solution control → Advection**; on the command line and in the
document, the `advection` key:

| `advection` | What it writes for velocity (`div(phi,U)` in `system/fvSchemes`) |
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

## Run control

A transient run's time step, stop time and saved times (#160). In the app they are the
Solve dialog's **Control** fields with **Fixed time step** on ([The Solve
dialog](#the-solve-dialog)); on the command line, the same values as `run_control`:

~~~sh
fluidcraft new case --solve-settings '{"run_control":{"time_step":0.0005,"stop_time":2.5,"time_steps":4000,"save_interval":{"seconds":0.005}}}'
~~~

| Key | Value |
|---|---|
| `time_step` | Time step size, s, more than 0. Fixed: the time step is not adjusted to the Courant number. |
| `stop_time` | Stop time, s, after the start (0 s). |
| `time_steps` (optional) | At most this many time steps, at least 1. Whichever limit is met first stops the run: the end time written is the stop time or the last capped time step, the earlier. |
| `save_interval` | `{"seconds": s}`, every so many seconds of simulated time, more than 0; or `{"time_steps": n}`, every so many time steps, at least 1. |

Times are in seconds and stored in SI (docs/adr/0007, docs/adr/0016); the **Unit
system** has no time unit yet (docs/units.md), so seconds are what every study enters. `time_step`, `stop_time` and `save_interval` are
required; a key missing, unknown or given twice, or a value that is not positive, is
refused before any file is written (``Run control: the stop time must be after the
start (0 s)``).

They are written into `system/controlDict`: `deltaT`, `endTime` (from 0, `stopAt
endTime`), `writeControl runTime` with `writeInterval` in seconds or `writeControl
timeStep` with a count, `adjustTimeStep no`, `purgeWrite 0` (saved times are never
deleted) and a `timePrecision` that names every saved time. A save interval in seconds
that is not a whole number of time steps is allowed: OpenFOAM saves the time step
nearest each multiple of it, so `new` warns and names the times that will be saved:

~~~text
Warning: the save interval (0.0025 s) is not a whole number of time steps (0.001 s), so each save is at the time step nearest a multiple of it: the flow is saved at 0.002, 0.005, 0.007, 0.01, 0.012, 0.015, … 0.02 s.
~~~

The run's last time step is saved only when it falls on the save interval. `new` also
reports how many time steps the run takes, how many times it saves, and roughly the disk
they take:

~~~text
Run control: 4000 time steps of 0.0005 s to 2 s; 400 saved times, the last at 2 s, roughly 31 MB on disk (77 kB each for the 1000-cell background mesh; the meshed cells differ, so it is rough).
~~~

The estimate counts the cells of the background mesh (`system/blockMeshDict`) and the
values a saved time holds per cell in ASCII: velocity, pressure and the face fluxes (7
values), and k, omega and nut with k-omega SST (10), at about 11 bytes each (measured on
an OpenFOAM 14 case: 611 758 bytes for 8000 cells' U, p and phi). Refinement regions and
wall layers usually add cells and snappyHexMesh removes the background cells inside the
body or outside the fluid, so it is a rough estimate, not a bound. A parallel run keeps each saved time in
its `processorN` folders.

The dialog's fields and the command line's keys give the same `controlDict` for the same
values.

Without `run_control` the generated run control is as before (docs/adr/0026): an
External flow case runs to 1 s with an adjustable time step, and Internal flow for three
flow-through times; `system/controlDict` is unchanged. A case written again after a
setup change takes the run control, and the app's status line then shows the same
warning and estimate as `new` (when the `controlDict` or the background mesh changed);
unset again, the generated `controlDict` comes back
(an External flow case's `controlDict` that Fluidcraft did not write with run control is
left as it is). Steady-state runs, Continue from and keeping only the last saved times
come with the Solve dialog's later parts (#30, #48) or later.

## In the study's document

The document saves them in its setup as `solve_settings`, each setting only when it
differs from its default (run control only when it is set, in seconds and counts):

~~~json
"solve_settings": {"advection": "first_order", "run_control": {"time_step": 0.0005, "stop_time": 2.5, "save_interval": {"time_steps": 10}}}
~~~

Changing length units and Model unit… with Resize the setup with the model leave them
alone: they hold no lengths.

A document without it, or without one of its settings, takes the default. A setting
this build can't read (a key or a value a later build wrote) does not stop the document
opening: the setting keeps its default here, and the entry is saved again as it was.
Builds before #158 keep the whole `solve_settings` entry when they save. A case written
from the document, and written again after a setup change, takes the settings.
