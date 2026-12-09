//! CLI-scoped sticky cancellation; local Unix process groups only.
use anyhow::{Context, Result};
use std::{future::Future, os::unix::process::CommandExt, path::Path, process::Stdio};
use tokio::sync::watch;
tokio::task_local! { static CANCEL: watch::Receiver<bool>; }
#[derive(Debug, thiserror::Error)]
#[error("execution cancelled")]
pub struct Cancelled;

pub fn check() -> Result<()> {
    if CANCEL.try_with(|r| *r.borrow()).unwrap_or(false) {
        return Err(Cancelled.into());
    }
    Ok(())
}
pub(crate) async fn cancelled() {
    match CANCEL.try_with(Clone::clone) {
        Ok(mut receiver) => loop {
            if *receiver.borrow_and_update() {
                return;
            }
            if receiver.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        },
        Err(_) => std::future::pending::<()>().await,
    }
}
/// Run with a caller-owned sticky cancellation channel (GUI and embedded hosts).
pub async fn with_receiver<T>(
    receiver: watch::Receiver<bool>,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    CANCEL.scope(receiver, work).await
}

pub async fn with_signals<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let (sender, receiver) = watch::channel(false);
    let signals = tokio::spawn(async move {
        tokio::select! { _ = interrupt.recv() => {}, _ = terminate.recv() => {} }
        let _ = sender.send(true);
        std::future::pending::<()>().await;
    });
    let result = CANCEL.scope(receiver, work).await;
    signals.abort();
    let _ = signals.await;
    result
}
fn signal_group(group: i32, signal: i32) -> Result<()> {
    anyhow::ensure!(group > 0, "invalid owned process group");
    // SAFETY: negative owned PGID targets only the child process group.
    if unsafe { libc::kill(-group, signal) } == -1 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::ESRCH) {
            return Err(error.into());
        }
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("process cleanup incomplete: {0}")]
pub struct CleanupIncomplete(pub String);

// Observe without reaping: the child PID pins the process-group identity until
// the last group signal. std::process::Child has no background reaper.
fn exited(pid: i32) -> Result<bool> {
    let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
    // SAFETY: valid writable siginfo, owned child PID, no reaping requested.
    let result = unsafe {
        libc::waitid(
            libc::P_PID,
            pid as u32,
            info.as_mut_ptr(),
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if result < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: successful waitid initialized info; si_pid is valid for SIGCHLD.
    Ok(unsafe { info.assume_init().si_pid() } != 0)
}
fn live_members(group: i32) -> Result<bool> {
    for entry in std::fs::read_dir("/proc")? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().parse::<u32>().is_err() {
            continue;
        }
        let path = entry.path().join("stat");
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if exited_during_scan(&e) => continue,
            Err(e) => return Err(e.into()),
        };
        let Some((_, tail)) = text.rsplit_once(") ") else {
            continue;
        };
        let parts: Vec<_> = tail.split_whitespace().collect();
        if parts.len() >= 3
            && parts[2].parse::<i32>().ok() == Some(group)
            && !matches!(parts[0], "Z" | "X")
        {
            return Ok(true);
        }
    }
    Ok(false)
}
/// A process that exits while `/proc` is scanned: its directory is gone
/// (`NotFound`, `NotADirectory`), or it is being torn down and reading its
/// `stat` fails with `ESRCH` (#102). Either way it is no longer a member.
fn exited_during_scan(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
    ) || error.raw_os_error() == Some(libc::ESRCH)
}
fn nonblocking(pipe: &impl std::os::fd::AsRawFd) -> Result<()> {
    // SAFETY: borrowed live pipe descriptor; preserve existing flags.
    let flags = unsafe { libc::fcntl(pipe.as_raw_fd(), libc::F_GETFL) };
    if flags < 0
        || unsafe { libc::fcntl(pipe.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
fn drain(pipe: &mut impl std::io::Read, bytes: &mut Vec<u8>) -> Result<bool> {
    let mut buffer = [0; 8192];
    // Bound each pass so continuous output cannot starve cancellation.
    for _ in 0..32 {
        match pipe.read(&mut buffer) {
            Ok(0) => return Ok(true),
            Ok(n) => bytes.extend_from_slice(&buffer[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}
pub async fn output(argv: &[String], cwd: Option<&Path>) -> Result<std::process::Output> {
    run(argv, cwd, true).await
}
/// [`output`] for a child whose output is private: it gets neither the
/// operation's environment nor its defaults, and reports no progress.
pub(crate) async fn output_unreported(
    argv: &[String],
    cwd: Option<&Path>,
) -> Result<std::process::Output> {
    run(argv, cwd, false).await
}
async fn run(argv: &[String], cwd: Option<&Path>, reported: bool) -> Result<std::process::Output> {
    check()?;
    let mut command = std::process::Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    if reported {
        crate::launch::prepare(&mut command);
    }
    let (mut child, mut log) = crate::run_log::spawn(&mut command)?;
    if !reported {
        log.say("Its output is the user's environment, so it is not shown.");
    }
    let mut feed = |out: &[u8], err: &[u8]| {
        if reported {
            crate::progress::feed(out);
            crate::progress::feed(err);
            log.out(out);
            log.err(err);
        }
    };
    if reported {
        crate::progress::begin(argv);
    }
    let group = child.id() as i32;
    let mut stdout = child.stdout.take().expect("configured stdout pipe");
    let mut stderr = child.stderr.take().expect("configured stderr pipe");
    let mut out = Vec::new();
    let mut err = Vec::new();
    let observed: Result<()> = async {
        nonblocking(&stdout)?;
        nonblocking(&stderr)?;
        loop {
            check()?;
            let seen = (out.len(), err.len());
            drain(&mut stdout, &mut out)?;
            drain(&mut stderr, &mut err)?;
            feed(&out[seen.0..], &err[seen.1..]);
            if exited(group)? { break; }
            tokio::select! { _ = cancelled() => { check()?; }, _ = tokio::time::sleep(std::time::Duration::from_millis(10)) => {} }
        }
        Ok(())
    }.await;
    // Even successful launchers must not leave group members running.
    let cleanup: Result<()> = async {
        let term = signal_group(group, libc::SIGTERM);
        if live_members(group).unwrap_or(true) {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        let kill = signal_group(group, libc::SIGKILL);
        term?;
        kill?;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let seen = (out.len(), err.len());
            let eof_out = drain(&mut stdout, &mut out)?;
            let eof_err = drain(&mut stderr, &mut err)?;
            feed(&out[seen.0..], &err[seen.1..]);
            if exited(group)? && !live_members(group)? && eof_out && eof_err {
                break;
            }
            anyhow::ensure!(
                tokio::time::Instant::now() < deadline,
                "group exit or pipe closure not confirmed"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        Ok(())
    }
    .await;
    if let Err(error) = cleanup {
        log.finish(&format!("cleanup not confirmed: {error}"));
        // Do not reap/reuse the group identifier or claim the case is unlocked.
        return Err(CleanupIncomplete(error.to_string()).into());
    }
    let status = child.wait().context("cannot reap exited launcher")?;
    log.end(&status);
    observed?;
    check()?;
    Ok(std::process::Output {
        status,
        stdout: out,
        stderr: err,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #102: a process that exits during the `/proc` scan is not a member,
    /// whether its directory is gone or reading its `stat` fails with ESRCH;
    /// any other error still fails the scan.
    #[test]
    fn a_process_that_exits_during_the_scan_is_not_an_error() {
        use std::io::{Error, ErrorKind};
        assert!(exited_during_scan(&Error::from(ErrorKind::NotFound)));
        assert!(exited_during_scan(&Error::from(ErrorKind::NotADirectory)));
        assert!(exited_during_scan(&Error::from_raw_os_error(libc::ESRCH)));
        assert!(!exited_during_scan(&Error::from_raw_os_error(libc::EPERM)));
        assert!(!exited_during_scan(&Error::from_raw_os_error(libc::EIO)));
    }

    /// A scan of this process's own group finds it: the scan still sees
    /// live members while other processes come and go.
    #[test]
    fn the_scan_finds_a_live_group() {
        // SAFETY: getpgrp has no preconditions.
        let group = unsafe { libc::getpgrp() };
        assert!(live_members(group).unwrap());
    }
}
