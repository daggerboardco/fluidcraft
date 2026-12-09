# One log per open study, written in the Case folder as it grows

When a mesh or a solve failed, the app could not show the command that ran or what it printed: Messages is short on purpose, and most tools' output was read and dropped. The **Log** (#251) records every process the app starts and what the app itself does, from opening a study to closing it.

Code that starts a process or changes a file reports to the log in scope, a task-local value as the operation's progress and cancellation are, so no function takes a log as an argument and the command line, which has none in scope, records nothing. Every process goes through one recorder (`src/run_log.rs`), which writes the command line before the process starts and how it ended after.

The log is written to `fluidcraft.log` in the open **Scenario**'s **Case folder** directly, without a buffer, line by line as the output arrives: what the app has read is in the file even if the app is killed. The Log tab keeps the last 20 000 lines (at most 16 MiB) in memory; the file keeps all of them. Export… reads the files back, so it holds the lines no longer in memory too.

## Considered options

- **One file in the Study folder:** rejected. A tool's output belongs with the case it worked on, and a Case folder copied on its own for a bug report should hold its log. A session that works on two Scenarios writes each part to its own Case folder; the tab and Export… join them in order.
- **Append every session to one file:** rejected. It grows without limit and mixes runs. The last session's log is kept as `fluidcraft-previous.log`, so the log of a crash is still there after the study is worked on again.
- **Make the file when a study is opened:** rejected. Looking at a study changes nothing on disk. The file is made when the case is first worked on (an operation starts, a command runs in the case or names something in it, or a file in it changes), and then holds what came before that too. A GPU query or an update check is in the Log but makes no file, so a crash's log is never pushed out by looking around.
- **Keep the log in the document:** rejected. It changes while the case is captured, and it would grow every save and recovery snapshot. Captures leave it out.

## Consequences

- The first Save of an example or a template copy moves the case into its new Case folder, with the log so far. The log goes on there in a new file, and the copied part is kept as `fluidcraft-previous.log`.
- Each open study has its own log object. A process that outlives its study, such as a download, ends its record in that study's log.
- Only one window writes a case's log: the file is locked, and a second window says so and keeps its lines in memory.
- If something else empties the log file, writing goes on at its end. Export… takes the lost lines from memory, and says how many are missing when they are no longer there.
- A log that can't be written (a full disk, a read-only folder, a link in its place) never fails the operation: the tab says so, the lines stay in memory like the others, and the new lines try again.
- The output of loading the OpenFOAM environment is the user's environment variables, so it is recorded as run but its output is not.
- A last line without its line break is recorded when it ends, or when the tool does.
- The log holds folder names and whatever the tools print. It stays on the computer; an exported log is the user's own file to share or not.
