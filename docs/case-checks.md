# Case checks before meshing and solving

OpenFOAM does more with a case than read numbers. It compiles and runs C++ written in case
files, loads shared libraries a case names, runs shell commands from a function object, and
reads files a case points to anywhere on the computer. A case from someone else can
therefore run code on this computer as soon as it is meshed or solved. Before Mesh and
Solve, Fluidcraft checks the case and asks first (#118, #119). Nothing in the case is run
to check it.

## What is checked

The files a run reads: `system`, `constant` (not the mesh's points, faces and cells, nor
surfaces in `triSurface`, `geometry` or `extendedFeatureEdgeMesh`), the `0` folder and the
latest time folder (`startFrom latestTime`), also in `processor*` folders. Files at the top
of the case (`Allrun`, `Allclean`: Fluidcraft never runs them), `*.orig` copies, `log.*`
files, `postProcessing`, `dynamicCode` and earlier time folders are not read by a run and
are not checked. Comments are ignored. A file over 64 MiB, an unreadable file and anything
past 20 000 files is listed as not checked; since it could hold code, it is asked about
whenever code would be.

**Code** (Preferences → Security, Run code in cases):

| Found | Why it matters |
|---|---|
| `#codeStream`, `#calc` | compiled and run while the file is read |
| a `#{ … #}` block | C++ compiled and run by OpenFOAM |
| `type coded…` (codedFixedValue, codedMixed, coded function objects and fvModels) | compiles and runs the code in its entries |
| `type systemCall` | runs shell commands |
| `libs (…)` | loads shared libraries; not asked about when every library named on the line is one of the OpenFOAM installation's own (under `platforms/*/lib`) |

**Outside the case folder** (Preferences → Security, Case files outside this case folder):
`#include`, `#includeIfPresent` and `#sinclude` targets, quoted file names (`file
"/data/profile.csv"`), `#includeEtc` targets with `..` or an absolute path, and links inside
the case whose target is outside it. A relative path is worked out from the folder of the
file it is written in, as OpenFOAM does; `$FOAM_CASE` is the case folder; a path through
another variable or `~` can't be told and counts as outside. Links are never followed.

Fluidcraft's own cases pass without a question: they use `#includeEtc
"caseDicts/…"` (an installation file) and `#includeFunc` (a function object by name).

## Settings

- **Run code in cases**: Ask (default) shows the code and its file; Allow for cases I created
  runs it in case folders New case made on this computer (remembered in the preferences file,
  at most 1000); Always also runs it in signed cases once signing exists (#120). A case from
  elsewhere that is not signed always asks.
- **Case files outside this case folder**: Ask (default), Only allowed folders (anything
  else is refused, with a status naming the file and what to do), Allow. Always allow in
  the question adds the folders the case reads from; Forget removes one. Only absolute
  folders count.

Neither setting is part of a profile. The question offers Allow once, Always allow these
folders (when only files outside the case were found) and Cancel.

## Limits

- The check reads the case as it is when Mesh or Solve starts; it is not a sandbox. A
  library from the installation can still be told by a case to do anything it supports.
- A `libs` list spread over several lines is always asked about.
- Opening a case does not check it; the check happens before the first run.
- Files OpenFOAM reads from the user's own settings (`~/.OpenFOAM`) or the installation are
  not case files and are not checked here; the OpenFOAM environment file has its own
  question.
