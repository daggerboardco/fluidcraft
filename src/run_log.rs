//! The Log (#251, CONTEXT.md): everything the app does while a study is
//! open, in full. Every process it starts is recorded with its command
//! line, folder, output, exit status and duration, beside the app's own
//! messages. The last lines are kept in memory for the Output bar's **Log**
//! tab; all of them are also written, as they arrive, to [`LOG_FILE`] in the
//! **Case folder**, so they are still there after the app is killed.
//!
//! Code that starts a process or changes a file reports to the log in
//! scope ([`scope`], [`scope_sync`]), as tools report their progress
//! ([`crate::progress`]). With none in scope (the command line) nothing is
//! recorded. The log is a record only: a log that can't be written never
//! fails the operation it records.
use anyhow::{ensure, Context, Result};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs::File;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::{Arc, Mutex, MutexGuard};

/// The log of the study's last session that ran something, in the Case folder.
pub const LOG_FILE: &str = "fluidcraft.log";
/// The log [`LOG_FILE`] replaced: the session before.
pub const PREVIOUS_LOG_FILE: &str = "fluidcraft-previous.log";
/// Most lines kept in memory; the file keeps every line.
pub const MAX_LINES: usize = 20_000;
/// Most text kept in memory, in bytes, for output with very long lines.
pub const MAX_BYTES: usize = 16 << 20;
/// After a failed write with more lines than this waiting, the next try
/// waits [`RETRY`]: each writes all of them again.
const RETRY_LINES: u64 = 1_000;
const RETRY: std::time::Duration = std::time::Duration::from_secs(1);
/// The source of the app's own lines.
const APP: &str = "app";

tokio::task_local! { static LOG: RefCell<Log>; }

/// Whether `name`, relative to a Case folder, is a log this module writes.
pub fn is_log_file(name: &str) -> bool {
    name == LOG_FILE || name == PREVIOUS_LOG_FILE
}

/// The log of the open study; clones are the same log.
#[derive(Clone)]
pub struct Log(Arc<Mutex<State>>);

/// A log file this log has written to, and the Case folder it is in.
struct Opened {
    /// Empty once the file was removed or replaced: not written any more.
    case: PathBuf,
    file: Arc<File>,
    end: u64,
    /// Something else shortened the file: what was written up to then can
    /// no longer be read from it.
    lost: bool,
}

/// Consecutive lines of the log, and where they were saved: the file and
/// its bytes from `start` to `end`. None: they could not be.
#[derive(Clone)]
struct Segment {
    first: u64,
    count: u64,
    saved: Option<(usize, u64, u64)>,
}

/// A piece of an export.
enum Part {
    File(Arc<File>, u64, u64),
    Text(String),
}

#[derive(Default)]
struct State {
    lines: VecDeque<String>,
    /// The number of the first line in `lines`, counted from 0.
    first: u64,
    bytes: usize,
    /// The open Scenario's Case folder.
    case: Option<PathBuf>,
    /// The case was worked on since the Case folder was set. Until then no
    /// file is made: looking at a study leaves nothing behind.
    active: bool,
    /// The study was closed: a process still running ends its record in the
    /// file it is in, and no other file is made.
    retired: bool,
    opened: Vec<Opened>,
    segments: Vec<Segment>,
    /// The number of the first line in no segment yet.
    next: u64,
    problem: Option<String>,
    /// No write before this, after one that failed.
    retry: Option<std::time::Instant>,
}

impl State {
    /// Let another log write these files. Closing them isn't enough: a
    /// process being started holds a copy of each until it runs.
    fn unlock(&self) {
        for opened in &self.opened {
            let _ = opened.file.unlock();
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.unlock();
    }
}

impl Default for Log {
    fn default() -> Self {
        let log = Self(Default::default());
        log.remark(&format!(
            "Fluidcraft {} log. Times are local ({}).",
            env!("CARGO_PKG_VERSION"),
            Clock::now().offset()
        ));
        log
    }
}

impl Log {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The study is closed; another gets a log of its own ([`replace`]).
    pub fn retire(&self) {
        let mut state = self.state();
        state.retired = true;
        // The file is free for the next log of the same case.
        state.unlock();
    }

    /// The open Scenario's Case folder, where the log is written from now
    /// on; None while there is none.
    pub fn set_case(&self, case: Option<&Path>) {
        let mut state = self.state();
        if state.case.as_deref() != case {
            // Lines about this case that couldn't be saved in it don't go
            // to the next one's file.
            if state.active {
                state.hold();
            }
            state.case = case.map(Path::to_owned);
            state.active = false;
            state.problem = None;
            state.retry = None;
        }
    }

    /// Record a message of the app's.
    pub fn remark(&self, text: &str) {
        self.state().add(APP, text.lines());
    }

    /// The case is being worked on: from here on the log is written to its
    /// Case folder, with what came before.
    pub fn begin_work(&self) {
        let mut state = self.state();
        state.active = true;
        state.retry = None;
        state.write();
    }

    /// Read the lines in memory, with the number of the first.
    pub fn read<R>(&self, read: impl FnOnce(&VecDeque<String>, u64) -> R) -> R {
        let state = self.state();
        read(&state.lines, state.first)
    }

    /// How many hold this log: a thread recording into it is one more.
    #[doc(hidden)]
    pub fn holders(&self) -> usize {
        Arc::strong_count(&self.0)
    }

    /// Why the log can't be written to the Case folder, if it can't.
    pub fn problem(&self) -> Option<String> {
        self.state().problem.clone()
    }

    /// Write the whole log, with the lines no longer in memory, to `path`,
    /// the file the user chose, through a temporary file beside it.
    pub fn export(&self, path: &Path) -> Result<()> {
        // The files are read after the lock is let go: copying a long log
        // doesn't hold up the tools writing to it.
        let (files, parts) = {
            let mut state = self.state();
            let files: Vec<_> = state.opened.iter().map(|o| o.file.clone()).collect();
            (files, state.parts())
        };
        if let Ok(there) = std::fs::symlink_metadata(path) {
            ensure!(
                there.is_file(),
                "{} is not a regular file (a link or a folder). Choose another name.",
                path.display()
            );
            let own = files
                .iter()
                .filter_map(|f| f.metadata().ok())
                .any(|m| (m.dev(), m.ino()) == (there.dev(), there.ino()));
            ensure!(
                !own,
                "{} is the log being written. Choose another name.",
                path.display()
            );
        }
        let name = path.file_name().context("no file name")?.to_string_lossy();
        let temporary = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let result = (|| -> Result<()> {
            use std::io::Write;
            let mut buffer = vec![0; 1 << 16];
            for part in parts {
                let (file, start, end) = match part {
                    Part::File(file, start, end) => (file, start, end),
                    Part::Text(text) => {
                        out.write_all(text.as_bytes())?;
                        continue;
                    }
                };
                let mut at = start;
                while at < end {
                    let count = buffer.len().min((end - at) as usize);
                    file.read_exact_at(&mut buffer[..count], at)
                        .with_context(|| format!("reading {LOG_FILE} in the Case folder"))?;
                    out.write_all(&buffer[..count])?;
                    at += count as u64;
                }
            }
            out.sync_all()?;
            std::fs::rename(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }
}

impl State {
    fn add<'a>(&mut self, source: &str, lines: impl Iterator<Item = &'a str>) {
        let time = Clock::now().text();
        for line in lines {
            let line = format!("{time} [{source}] {}", line.trim_end());
            self.bytes += line.len();
            self.lines.push_back(line);
        }
        // Written before any is trimmed.
        self.write();
        while self.lines.len() > MAX_LINES || (self.bytes > MAX_BYTES && self.lines.len() > 1) {
            self.bytes -= self.lines.pop_front().map_or(0, |l| l.len());
            self.first += 1;
        }
    }

    /// The number after the last line's.
    fn total(&self) -> u64 {
        self.first + self.lines.len() as u64
    }

    /// `path` is being worked on: the log starts in the Case folder if it
    /// is inside it.
    fn touch(&mut self, path: &Path) {
        let Some(case) = self.case.as_ref().filter(|_| !self.active) else {
            return;
        };
        self.active =
            path.starts_with(case) || case.canonicalize().is_ok_and(|case| path.starts_with(case));
    }

    /// Keep the lines not in a file as lines that are in none.
    fn hold(&mut self) {
        let total = self.total();
        if self.next < total {
            self.segments.push(Segment {
                first: self.next,
                count: total - self.next,
                saved: None,
            });
            self.next = total;
        }
    }

    /// The lines from `first` still in memory, and a line for those that
    /// are not.
    fn text(&self, first: u64, count: u64) -> String {
        let end = first + count;
        let from = first.max(self.first).min(end);
        let mut text = String::new();
        if from > first {
            text = format!("({} lines are missing here)\n", from - first);
        }
        let skip = from.saturating_sub(self.first) as usize;
        for line in self.lines.iter().skip(skip).take((end - from) as usize) {
            text.push_str(line);
            text.push('\n');
        }
        text
    }

    /// The whole log, in order.
    fn parts(&mut self) -> Vec<Part> {
        self.notice_lost();
        let mut parts: Vec<Part> = self
            .segments
            .iter()
            .map(|segment| match segment.saved {
                Some((opened, start, end)) if !self.opened[opened].lost => {
                    Part::File(self.opened[opened].file.clone(), start, end)
                }
                _ => Part::Text(self.text(segment.first, segment.count)),
            })
            .collect();
        parts.push(Part::Text(self.text(self.next, self.total() - self.next)));
        parts
    }

    /// A file shorter than what was written to it (emptied in an editor or
    /// a shell) has lost it: writing goes on at its end.
    fn notice_lost(&mut self) {
        for index in 0..self.opened.len() {
            let opened = &mut self.opened[index];
            let length = opened.file.metadata().map_or(opened.end, |m| m.len());
            if !opened.lost && length < opened.end {
                opened.lost = true;
                let next = Opened {
                    case: std::mem::take(&mut opened.case),
                    file: opened.file.clone(),
                    end: length,
                    lost: false,
                };
                self.opened.push(next);
            }
        }
    }

    /// The file of the open case, made when there is none yet.
    fn file(&mut self, case: &Path) -> Result<usize> {
        self.notice_lost();
        let id = |m: std::fs::Metadata| (m.dev(), m.ino());
        if let Some(index) = self.opened.iter().position(|o| o.case == case) {
            let opened = &mut self.opened[index];
            let there = std::fs::symlink_metadata(case.join(LOG_FILE)).ok().map(id);
            // Closed: the next log of this case may have moved it aside.
            if self.retired || opened.file.metadata().ok().map(id) == there {
                return Ok(index);
            }
            // Removed or replaced: its lines are still read through the
            // open file, and a new one is started.
            opened.case = PathBuf::new();
        }
        self.opened.push(Opened {
            case: case.to_owned(),
            file: Arc::new(create(case)?),
            end: 0,
            lost: false,
        });
        Ok(self.opened.len() - 1)
    }

    /// Write the lines waiting to the Case folder's file. A failure is
    /// shown in the Log tab, the lines stay in memory as long as the others
    /// do, and the next line tries again from the same place.
    fn write(&mut self) {
        let (true, Some(case)) = (self.active, self.case.clone()) else {
            return;
        };
        if self.retry.is_some_and(|at| std::time::Instant::now() < at) {
            return;
        }
        // A case not created yet: its lines wait for it.
        if self.next == self.total() || std::fs::symlink_metadata(&case).is_err() {
            return;
        }
        if self.retired && !self.opened.iter().any(|o| o.case == case) {
            return;
        }
        let result = (|| -> Result<()> {
            let index = self.file(&case)?;
            let (first, count) = (self.next, self.total() - self.next);
            let text = self.text(first, count);
            let opened = &mut self.opened[index];
            let start = opened.end;
            if let Err(error) = opened.file.write_all_at(text.as_bytes(), start) {
                // Nothing half written stays: the next try may be shorter.
                let _ = opened.file.set_len(start);
                return Err(error.into());
            }
            opened.end += text.len() as u64;
            let end = opened.end;
            match self.segments.last_mut() {
                Some(Segment {
                    count: before,
                    saved: Some((last, _, to)),
                    ..
                }) if *last == index => {
                    *before += count;
                    *to = end;
                }
                _ => self.segments.push(Segment {
                    first,
                    count,
                    saved: Some((index, start, end)),
                }),
            }
            self.next = first + count;
            Ok(())
        })();
        self.problem = result.err().map(|e| format!("{e:#}"));
        let long = self.problem.is_some() && self.total() - self.next > RETRY_LINES;
        self.retry = long.then(|| std::time::Instant::now() + RETRY);
    }
}

/// A new [`LOG_FILE`] in `case`; one left by an earlier session becomes
/// [`PREVIOUS_LOG_FILE`]. Links are never followed or replaced, and a log
/// another window is writing is left to it.
fn create(case: &Path) -> Result<File> {
    ensure!(
        std::fs::symlink_metadata(case)?.is_dir(),
        "{} is a link or a file, not the Case folder",
        case.display()
    );
    let (path, previous) = (case.join(LOG_FILE), case.join(PREVIOUS_LOG_FILE));
    let exists = |path: &Path| -> Result<bool> {
        match std::fs::symlink_metadata(path) {
            Ok(there) => {
                ensure!(
                    there.is_file(),
                    "{} is a link or a folder; move it away so the log can be written",
                    path.display()
                );
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e).with_context(|| format!("looking at {}", path.display())),
        }
    };
    if exists(&path)? {
        exists(&previous)?;
        let last = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path);
        // A file system without locks says neither.
        if let Ok(Err(std::fs::TryLockError::WouldBlock)) = last.map(|last| last.try_lock()) {
            anyhow::bail!("another Fluidcraft window is writing {}", path.display());
        }
        std::fs::rename(&path, &previous)
            .with_context(|| format!("keeping the last log as {}", previous.display()))?;
    }
    // `create_new` refuses a link that appeared since.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .with_context(|| format!("creating {}", path.display()))?;
    let _ = file.try_lock();
    Ok(file)
}

/// Run `work` recording into `log`.
pub async fn scope<T>(log: Log, work: impl std::future::Future<Output = T>) -> T {
    LOG.scope(RefCell::new(log), work).await
}

/// [`scope`] for code that is not async.
pub fn scope_sync<T>(log: &Log, work: impl FnOnce() -> T) -> T {
    LOG.sync_scope(RefCell::new(log.clone()), work)
}

/// The log in scope is `log` from now on: another study was opened. What
/// runs already keeps its own.
pub fn replace(log: &Log) {
    let _ = LOG.try_with(|current| current.replace(log.clone()));
}

/// The log in scope.
pub fn current() -> Option<Log> {
    LOG.try_with(|log| log.borrow().clone()).ok()
}

/// `work` for another thread, recording into the log in scope here.
pub fn inherit<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let log = current();
    move || match log {
        Some(log) => scope_sync(&log, work),
        None => work(),
    }
}

/// [`Log::remark`] in the log in scope.
pub fn remark(text: impl AsRef<str>) {
    if let Some(log) = current() {
        log.remark(text.as_ref());
    }
}

/// Record that the app wrote `path`.
pub fn wrote(path: &Path) {
    changed("Wrote", path);
}

/// Record that the app deleted `path`.
pub fn deleted(path: &Path) {
    changed("Deleted", path);
}

fn changed(what: &str, path: &Path) {
    if let Some(log) = current() {
        let mut state = log.state();
        state.touch(path);
        state.add(APP, format!("{what} {}", path.display()).lines());
    }
}

/// A process being recorded; its lines carry the tool's name.
pub struct Running {
    log: Option<Log>,
    source: String,
    started: std::time::Instant,
    /// The last line of each stream while it is incomplete.
    partial: [Vec<u8>; 2],
    ended: bool,
}

/// Record that `command` is about to start.
pub fn command(command: &Command) -> Running {
    let argv: Vec<String> = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let log = current();
    let step = crate::progress::step_name(&argv);
    let source = step.split(" on ").next().unwrap_or_default().to_owned();
    if let Some(log) = &log {
        let line: Vec<String> = argv.iter().map(|a| quoted(a)).collect();
        let mut text = format!("$ {}", line.join(" "));
        let folder = match command.get_current_dir() {
            Some(folder) => Some(folder.to_owned()),
            None => std::env::current_dir().ok(),
        };
        if let Some(folder) = folder {
            text.push_str(&format!("\nin the folder {}", folder.display()));
        }
        if let Some((_, ranks)) = step.split_once(" on ") {
            text.push_str(&format!("\non {ranks}"));
        }
        let mut state = log.state();
        // Only a command that works on the case starts its log file.
        if let Some(folder) = command.get_current_dir() {
            state.touch(folder);
        }
        for argument in command.get_args() {
            state.touch(Path::new(argument));
        }
        state.add(&source, text.lines());
    }
    Running {
        log,
        source,
        started: std::time::Instant::now(),
        partial: Default::default(),
        ended: false,
    }
}

impl Running {
    /// Record a line about the process.
    pub fn say(&self, text: &str) {
        if let Some(log) = &self.log {
            log.state().add(&self.source, text.lines());
        }
    }

    /// Standard output arrived.
    pub fn out(&mut self, bytes: &[u8]) {
        self.feed(0, bytes);
    }

    /// Standard error arrived.
    pub fn err(&mut self, bytes: &[u8]) {
        self.feed(1, bytes);
    }

    fn feed(&mut self, stream: usize, bytes: &[u8]) {
        let Some(log) = &self.log else { return };
        let partial = &mut self.partial[stream];
        let seen = partial.len();
        partial.extend_from_slice(bytes);
        let Some(end) = partial[seen..].iter().rposition(|b| *b == b'\n') else {
            return;
        };
        let rest = partial.split_off(seen + end + 1);
        let text = std::mem::replace(partial, rest);
        log.state()
            .add(&self.source, String::from_utf8_lossy(&text).lines());
    }

    /// The process ended.
    pub fn end(self, status: &ExitStatus) {
        use std::os::unix::process::ExitStatusExt;
        let how = match (status.code(), status.signal()) {
            (Some(code), _) => format!("exit status {code}"),
            (None, Some(signal)) => format!("stopped by signal {signal}"),
            (None, None) => status.to_string(),
        };
        self.finish(&how);
    }

    /// The process ended another way, or never started: say how.
    pub fn finish(mut self, how: &str) {
        self.close(how);
    }

    fn close(&mut self, how: &str) {
        self.ended = true;
        if let Some(log) = &self.log {
            // Its last lines are tried at once.
            log.state().retry = None;
        }
        for partial in std::mem::take(&mut self.partial) {
            self.say(&String::from_utf8_lossy(&partial));
        }
        self.say(&format!(
            "Ended: {how}, after {:.2} s",
            self.started.elapsed().as_secs_f64()
        ));
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.ended {
            self.close("stopped by Fluidcraft");
        }
    }
}

/// [`Command::output`], recorded.
pub fn output(command: &mut Command) -> std::io::Result<std::process::Output> {
    let mut running = self::command(command);
    match command.output() {
        Ok(output) => {
            running.out(&output.stdout);
            running.err(&output.stderr);
            running.end(&output.status);
            Ok(output)
        }
        Err(error) => {
            running.finish(&format!("could not start: {error}"));
            Err(error)
        }
    }
}

/// [`Command::spawn`], recorded: the child and its record, to give its
/// output and how it ended.
pub fn spawn(command: &mut Command) -> std::io::Result<(std::process::Child, Running)> {
    let running = self::command(command);
    match command.spawn() {
        Ok(child) => Ok((child, running)),
        Err(error) => {
            running.finish(&format!("could not start: {error}"));
            Err(error)
        }
    }
}

/// `argument` as a shell takes it, so a command line can be run again.
fn quoted(argument: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b);
    if !argument.is_empty() && argument.bytes().all(plain) {
        argument.to_owned()
    } else {
        format!("'{}'", argument.replace('\'', r"'\''"))
    }
}

/// The local time.
struct Clock(libc::tm, u32);

impl Clock {
    fn now() -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let seconds = now.as_secs() as libc::time_t;
        let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
        // SAFETY: both pointers are valid, and all-zero is a valid `tm`
        // should the call fail.
        let tm = unsafe {
            libc::localtime_r(&seconds, tm.as_mut_ptr());
            tm.assume_init()
        };
        Self(tm, now.subsec_millis())
    }

    /// `2026-12-09 14:03:22.123`.
    fn text(&self) -> String {
        let Self(t, millis) = self;
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{millis:03}",
            t.tm_year + 1900,
            t.tm_mon + 1,
            t.tm_mday,
            t.tm_hour,
            t.tm_min,
            t.tm_sec
        )
    }

    /// `UTC-05:00`.
    fn offset(&self) -> String {
        let minutes = self.0.tm_gmtoff / 60;
        let sign = if minutes < 0 { '-' } else { '+' };
        let minutes = minutes.abs();
        format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
#[path = "run_log_tests.rs"]
mod tests;
