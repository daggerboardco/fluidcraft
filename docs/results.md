# Saved-result inspection

Only solve and parallel execute solvers. Results and monitor are one-shot, read-only
inspection commands: they never launch tools, update a report or change case contents.
They do not require OpenFOAM on PATH. Monitor is not live job control.

    fluidcraft solve <case>
    fluidcraft results <case>
    fluidcraft monitor <case> --threshold 0.00001
    fluidcraft results <case> --log <existing-solver-log>

The former solver/backend options on inspection commands are removed intentionally.
Use solve explicitly to run again. Existing cases without a report require an explicit
log or an explicit new solve; there is no automatic fallback execution.

## Report lifecycle

Execution stores fluidcraft-run.json in the case with schema version, state, rank count
and parsed residual records. It records running before starting tools, completed only
after successful execution (including parallel reconstruction), and failed on caught
execution errors. Failed records do not expose potentially private error text. Interrupted
runs remain incomplete. A new run replaces the latest report, not an immutable run archive.

Each solve also records which OpenFOAM it runs with in `fluidcraft-openfoam.json` (#71):
`{"format": 1, "version": "14", "distribution": "openfoam.org"}`. It is written under the
case lock after the report says running and before the solver starts: the version the
tools report, and the distribution the installation names in its `etc/bashrc` (absent
when it names none). When the version can't be found, an older record is removed so the
case never names an OpenFOAM it didn't run with. The Solve branch shows it ("Last solve
ran with openfoam.org OpenFOAM 14"). The record is read only as a regular file of at most
64 KiB; a link or anything else is ignored.

An exclusive .fluidcraft-run.lock prevents cooperating Fluidcraft writers from overlapping.
It records its owner (process id, start time and boot) and why it is held: a mutation or
a document capture. Reports use a same-directory temporary file and rename so readers never
see partial JSON. Inspection refuses a case with a lock, except a capture lock, which only
reads the case. A lock records its owner: process, start time, boot, host name, machine ID,
PID namespace and a unique nonce. It is stale when its owner has exited (the process is
gone, its PID now belongs to a process started at another time, or the machine has
restarted) and no process works in its case. A stale lock is cleared when a lock is next
acquired and when the app opens its case (one check per case at a time, waited for at most
0.25 s, so a slow mount never holds the app); the status says so. Acquiring a lock waits up
to 1 s while another thread of the same app is clearing it. Start-up reads no case. One process clears at a time,
under a `.fluidcraft-run.lock.clearing` file (written aside and linked into place, so never seen empty), and removes the lock only if it still holds
the record judged stale. A lock is never cleared automatically when it has no owner record
(an earlier version), was taken on another machine or in another PID namespace, lies on a
file system that is not a known local one (ext2/3/4, XFS, Btrfs, tmpfs, ZFS, F2FS,
overlayfs, ramfs, vfat, exFAT, NTFS, bcachefs, JFS, ReiserFS; so never on NFS, SMB/CIFS,
FUSE and the like), when /proc hides or denies the owner's process, or when a `.clearing`
file is left without a live owner (or empty); verify no process still uses the case before removing it, a leftover
`.clearing` file or a .fluidcraft-run.tmp file by hand. External tools do not honor this
lock.

## Exit status and limits

Results and monitor both return zero only when a completed saved report has finite,
nonnegative residuals and every recorded final residual meets the finite, nonnegative
threshold. Otherwise they return nonzero. This retains the all-recorded-residual diagnostic,
not a last-iteration criterion. It is not physical convergence or CFD accuracy.
Results inspection also fails on the plausibility check (#241): a completed report whose
saved results are not plausible — a speed far beyond the inflow the case was set up with,
or a value that is not a number — is not reported as passing. The check runs only on a
case's own saved report, not on an inspection with an explicitly selected external log.

Explicit external logs require exactly one End marker as the final nonblank line, parsed finite residuals and no recognized
fatal/nonfinite diagnostic. Concatenated or appended runs are rejected as ambiguous. They cannot certify exit status or successful reconstruction;
that uncertainty is printed. The parser is not a universal OpenFOAM log validator.

Reports describe the last recorded execution, not the current field files: manual edits,
external solves and copied reports are not provenance-verified. Field freshness, physical
conservation, accuracy, immutable archives and bounded streaming are separate work.
Reports and logs may contain private inputs; inspect them before sharing.

## Regression checks

    FLUIDCRAFT_TEST_BINARY=<binary> python3 -m unittest discover -s scripts -p 'test_results.py'

The tests check inspection with an empty executable PATH and unchanged file hashes/mtimes,
missing/malformed/failed reports, stale-success prevention, locks, nonfinite data and invalid
thresholds. Hosted build CI runs them against its release executable. Real Foundation 14
serial/two-rank checks remain opt-in through scripts/test_openfoam14.py.
