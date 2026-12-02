# Case checks before meshing and solving

OpenFOAM does more with a case than read numbers. It compiles and runs C++ written in case
files, loads shared libraries a case names, runs shell commands from a function object, and
reads files a case points to anywhere on the computer. A case from someone else can
therefore run code on this computer as soon as it is meshed or solved. Before Mesh and
Solve, Fluidcraft checks the case and asks first (#118, #119). Nothing in the case is run
to check it. The rule throughout: anything that could be code counts as code, and is asked
about; the check never guesses that something is harmless. A case can be
signed so that the person who made it can be told (#120).

## What is read

Every file in the case folder, at any depth up to 16 folders: files at the top, hidden files,
`*.orig` copies, every time folder, the mesh (`polyMesh/*`), `postProcessing`, surfaces
(`triSurface`, `geometry`), `processor*` folders. Compressed files (`*.gz`, which OpenFOAM
reads in place of the plain file) are read uncompressed.

Three kinds of file are read only when a case file `#include`s them, since OpenFOAM reads
them as nothing else: `log.*` files, scripts (files starting with `#!`, such as `Allrun`;
Fluidcraft never runs them) and binary surfaces or pictures (`.stl`, `.obj`, `.vtk`, `.vtp`,
`.vtu`, `.vtm`, `.ply`, `.glb`, `.png`, `.jpg`, `.gif`, `.bmp`, `.pdf`, `.step` and the like
holding a zero byte).

Files are split into tokens with OpenFOAM's own rules: `//` and `/* … */` comments, strings in
`"…"` where `\"` is a quote inside the string and `\\` an escaped backslash, `#{ … #}` code
blocks, `#directives` and `$macros` only at the start of a token, keywords and values across
lines and next to brackets (`{type coded;}`).

**Links** inside the case are never followed. Each one is listed as a file not checked (what
it leads to could hold code); one that points out of the case folder also counts as a file
outside the case.

**dynamicCode**: a `dynamicCode` folder holding anything is code compiled by an earlier run.
OpenFOAM loads it instead of compiling the source again, so the source the question would
show is not what runs. Whenever code would be asked about, Mesh and Solve are refused with a
status naming the folder; delete it and try again. Where code runs without asking (Allow for
cases I created, in a case made here), it is part of the same trust and is not refused.

A file over 256 MiB, an unreadable file, anything that is not a plain file or folder,
anything past 100 000 files, 4 GiB in all or 16 folders deep is listed as not checked; since
it could hold code, it is asked about whenever code would be.

## Code

Preferences → Security, Run code in cases.

| Found | Why it matters |
|---|---|
| `#codeStream`, `#calc` | compiled and run while the file is read |
| any other directive except `#include`, `#includeIfPresent`, `#sinclude`, `#includeEtc`, `#includeFunc`, `#includeModel`, `#includeConstraint`, `#remove`, `#inputMode`, `#merge`, `#overwrite`, `#default`, `#warn`, `#error`, `#else`, `#endif`, `#neg` (so `#if`, `#ifeq`, `#elif` and directives Fluidcraft does not know) | may compile or run code |
| a `#{ … #}` block | C++ compiled and run by OpenFOAM |
| `code`, or `code` followed by a capital (`codeInclude`, `codeOptions`, `codeLibs`, `codeExecute`, …), quoted or not, anywhere | C++ compiled and run |
| any value starting `coded` (`codedFixedValue`, `codedMixed`, `coded` function objects, fvModels and Function1s), anywhere | compiles and runs the code in its entries |
| `systemCall`, anywhere | runs shell commands |
| `type` set through a macro (`type $kind;`, `type $:a.b;`) | what it selects can't be told without running OpenFOAM |
| `libs`, `functionObjectLibs`, `codeLibs` (any keyword ending `Libs`), quoted or not, anywhere | loads shared libraries |
| a quoted pattern keyword (`".*"`, `"li.*"`, `"(a\|b)"`) whose value is not a dictionary or a number | it also sets any `libs`, `type` or `code` entry it matches |
| `#includeFunc`, `#includeModel` or `#includeConstraint` whose arguments mention `libs`, `type`, `code`, `systemCall`, `$` or `#` | its arguments are added to the function's entries |

`libs` is not asked about only when it is a plain list of bare library names (no `/`, `\`,
`$`, `~`, `<` or `..`) and each is one of the OpenFOAM installation's own (a `*.so` under
`platforms/*/lib`). A library named with a folder is loaded from that folder (OpenFOAM runs in
the case folder), whatever its name, so it always asks; so does a list through a macro.

## Outside the case folder

Preferences → Security, Case files outside this case folder.

- `#include`, `#includeIfPresent` and `#sinclude` targets, quoted or not, worked out from the
  folder of the file they are written in, as OpenFOAM does. A target inside the case is read
  (even a log, script or binary file, see above).
- Any other quoted string that looks like a path (holds `/`, starts with `~`, `$` or `<`, or is
  `..`), such as `file "/data/profile.csv"`: worked out from the case folder, where OpenFOAM
  runs, and from the folder of its file; either leaving the case counts.
- `#includeEtc` targets that are absolute or use `..`, `$`, `~` or `<`.
- `#includeFunc` names with a folder in them, and path-like strings in their arguments.
- Links whose target is outside the case.

`$FOAM_CASE`, `${FOAM_CASE}` and `<case>` are the case folder and `<constant>` and `<system>`
its folders, only as a whole name followed by `/` or nothing: `$FOAM_CASEX` is another
variable. A path through any other variable, `~` or tag can't be told and counts as outside.

Fluidcraft's own cases pass without a question: they use `#includeEtc "caseDicts/…"` (an
installation file), `#includeFunc` by name, and only numbers or dictionaries after pattern
keywords.

## Settings

- **Run code in cases**: Ask (default) shows the code and its file; Allow for cases I created
  runs it in case folders New case made on this computer (remembered in the preferences file,
  at most 1000); Always also runs it in cases signed by a trusted key (below). A case from
  elsewhere that is not signed always asks.
- **Case files outside this case folder**: Ask (default), Only allowed folders (anything
  else is refused, with a status naming the file and what to do), Allow. Forget removes an
  allowed folder. Only absolute folders count.

The question offers Allow once, Always allow these folders and Cancel. Always allow these
folders is offered only when only files outside the case were found and each leads into a
known folder; the question lists exactly the folders it adds (the folder each file is in, or
the folder a link points to). It is never offered for the root folder, the home folder or a
folder holding the home folder.

Neither setting is part of a profile.

## Signed cases (#120)

Preferences → Security → **Signing** (all off by default): **Sign cases when saving**, the
**Signing key** (the secret keys GnuPG lists; Refresh looks again) and the **Trusted keys**
(full fingerprints; typed and added with Trust, removed with Forget).

On Save, GnuPG signs a manifest of the case folder: every folder, every file with its
SHA-256 and every link with its target, whatever OpenFOAM might read (the mesh, every time
folder, `dynamicCode`, logs, scripts, hidden files; all of it, not only what the check
reads). Only the three signature files are left out: `fluidcraft-signature.manifest`,
`fluidcraft-signature.sig` (detached signature) and `fluidcraft-signature.key` (the
signer's public key), written at the top of the case folder. Each name in the manifest is
written byte for byte with every character but letters, digits and `._-/+,=@~` as `%XX`, so
each line reads back one way only. The manifest also holds the case's identity (random,
made when the case is first signed and kept when it is signed again) and the time it was
signed; the question shows the date. Fluidcraft never reads or exports a secret key; GnuPG
may ask for the passphrase or a smartcard PIN through its own pinentry. A signature file
that is a link is refused, never followed.

A signature never vouches for code nobody looked at. Sign cases when saving signs a case
with code only when that code (and any file the check could not read) was allowed in the
case question this session, with its file unchanged since; otherwise the status says
"Saved, but the case was not signed" and names the file. A case holding `dynamicCode` is
never signed: delete it (OpenFOAM builds it again) and save again. Since a run adds files
(logs, times, `postProcessing`), a case changes when it is solved; save again to sign it as
it is now.

When the check finds code, the signature is verified: the files must match the manifest now,
and GnuPG checks the signature with only the case's public key in a throwaway keyring. It
counts only when the signing key's fingerprint (or its primary key's) is a trusted key; the
name on a key is not proof. With **Run code in cases** set to Always, code in a case signed by
a trusted key runs without asking. In every other case the question says what the signature
showed: signed on a date by a trusted key, signed by a key not trusted (with its
fingerprint), changed since it was signed, or not usable.

### What a signature can't do

- **Replay**: an older signed copy of a case, with files exactly as they were then, still
  verifies. If you signed a version you no longer trust, the date in the question is how to
  tell; Fluidcraft does not remember which versions it has seen.
- **Revocation**: the key in the case can't say it was revoked. Fluidcraft also looks the
  signing key up in your own GnuPG keyring, and refuses the signature when the key or the
  signing subkey is revoked there; import the revocation (from the signer or a key server)
  for that to work. Forget removes a key from the trusted keys at once.

## Limits

- The check reads the case as it is when Mesh or Solve starts; it is not a sandbox. A
  library from the installation can still be told by a case to do anything it supports.
- "Cases I created" is trust by place: Fluidcraft remembers the folders New case made, not
  what is in them. Whatever is in such a folder when it runs counts as created here, even if
  it was replaced since (by unpacking another case over it, for example). Keep Ask if other
  people or programs can write to your case folders.
- Opening a case does not check it; the check happens before each run.
- Files OpenFOAM reads from the user's own settings (`~/.OpenFOAM`) or the installation are
  not case files and are not checked here; the OpenFOAM environment file has its own
  question.
- A binary surface or picture is read only when a case file includes it. A function object
  that reads a dictionary from a file name it is given would read a file the check skipped
  as binary; such names are still checked for leaving the case.
