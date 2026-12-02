//! Problem reports and update checks (#121).
//!
//! A problem report is plain text the user sees in full before it goes
//! anywhere: the versions, the last status and the operation's log, with
//! paths on this computer, the user's and computer's names and process ids
//! removed. Where it goes is a setting: a private report (no private
//! address exists yet, so it is copied by hand) or a GitHub issue draft in
//! the Fluidcraft repository (the issue form opened in the browser, filled
//! in, sent by the user; who can read it depends on the repository).
//!
//! Update checks stay off until the user turns them on, and run only against
//! a release channel; none exists yet ([`RELEASE_CHANNEL`] is `None`), so
//! nothing here contacts a server.
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Where GitHub issue drafts are filed (the Fluidcraft repository; who can
/// read an issue there is the repository's setting, not Fluidcraft's).
pub const ISSUE_FORM: &str = "https://github.com/daggerboardco/fluidcraft/issues/new";

/// The release channel update checks ask, once one exists. Its server is
/// named on Preferences → Security before the user turns checks on.
pub const RELEASE_CHANNEL: Option<&str> = None;

/// How often an update check repeats while Fluidcraft runs.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Most characters of log kept in a report.
const LOG_CHARS: usize = 6000;
/// Most characters of a report put into a draft link (browsers and the
/// issue form cut long links).
const DRAFT_CHARS: usize = 5000;

/// Where Report an issue sends a report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    /// Privately to the maintainers. No private address is set up yet:
    /// the report is shown to copy.
    #[default]
    Private,
    /// A GitHub issue draft in the Fluidcraft repository, opened in the
    /// browser to review and send.
    GithubDraft,
}

/// What a report says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub fluidcraft: String,
    pub os: String,
    /// "openfoam.org OpenFOAM 14", or how it stands.
    pub openfoam: String,
    /// The last status line.
    pub status: String,
    /// The last operation's log (the end of it).
    pub log: String,
}

impl Report {
    /// The report as the user sees and sends it, scrubbed ([`Scrub`]).
    pub fn text(&self, scrub: &Scrub) -> String {
        let log: String = {
            let chars: Vec<char> = self.log.chars().collect();
            let start = chars.len().saturating_sub(LOG_CHARS);
            chars[start..].iter().collect()
        };
        let mut out = String::new();
        out.push_str("What happened:\n\n(describe what you did and what you expected)\n\n");
        out.push_str(&format!("Fluidcraft: {}\n", self.fluidcraft));
        out.push_str(&format!("System: {}\n", self.os));
        out.push_str(&format!("OpenFOAM: {}\n", scrub.apply(&self.openfoam)));
        out.push_str(&format!("Last status: {}\n", scrub.apply(&self.status)));
        if !log.trim().is_empty() {
            out.push_str("\nLog (the end of the last operation's output):\n\n");
            out.push_str(&scrub.apply(&log));
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
        out
    }
}

/// Removes local paths, the user's and the computer's names and process
/// ids from report text.
#[derive(Clone, Debug, Default)]
pub struct Scrub {
    /// Folders replaced by a name for what they are, longest first:
    /// ("/srv/someone/studies/pipe", "<study folder>").
    named: Vec<(String, String)>,
    /// The OpenFOAM installation: `<OpenFOAM>`, the part below it kept.
    openfoam: Option<String>,
    home: Option<String>,
    user: Option<String>,
    /// The computer's name, and its first part when that is long enough.
    hosts: Vec<String>,
}

/// OpenFOAM's banner lines whose value names this computer, a process or a
/// local folder (`Host   : "name"`).
const BANNER_REMOVED: [&str; 7] = ["Host", "PID", "Case", "Slaves", "Hosts", "Roots", "User"];

fn usable_folder(path: &Path) -> Option<String> {
    (path.is_absolute() && path.components().count() > 1)
        .then(|| path.to_string_lossy().trim_end_matches('/').to_owned())
}

impl Scrub {
    /// `named`: folders to call by what they are (the case folder, the
    /// study folder); `home`: everything below it is removed; `user`, the
    /// login name, is replaced wherever it appears as a word.
    pub fn new(named: &[(&Path, &str)], home: Option<&Path>, user: Option<&str>) -> Self {
        let mut named: Vec<(String, String)> = named
            .iter()
            .filter_map(|(path, name)| Some((usable_folder(path)?, format!("<{name}>"))))
            .collect();
        named.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        Self {
            named,
            openfoam: None,
            home: home.and_then(usable_folder),
            user: user.filter(|u| u.len() >= 2).map(str::to_owned),
            hosts: Vec::new(),
        }
    }

    /// Also call the OpenFOAM installation folder `<OpenFOAM>`, keeping the
    /// part below it (`<OpenFOAM>/etc/bashrc`).
    pub fn with_openfoam(mut self, root: &Path) -> Self {
        self.openfoam = usable_folder(root);
        self
    }

    /// Also replace the computer's name (and its first part) as a word.
    pub fn with_host(mut self, host: Option<&str>) -> Self {
        self.hosts.clear();
        if let Some(host) = host.filter(|h| h.len() >= 2) {
            self.hosts.push(host.to_owned());
            if let Some((first, _)) = host.split_once('.') {
                if first.len() >= 3 {
                    self.hosts.push(first.to_owned());
                }
            }
        }
        self
    }

    /// `text` with OpenFOAM's banner values for the host, processes and case,
    /// the named folders, everything below the home folder, every other
    /// absolute path and the user's and computer's names taken out.
    pub fn apply(&self, text: &str) -> String {
        let mut out = remove_banner_values(text);
        for (path, name) in &self.named {
            out = out.replace(path.as_str(), name);
        }
        if let Some(openfoam) = &self.openfoam {
            out = out.replace(openfoam.as_str(), "<OpenFOAM>");
        }
        if let Some(home) = &self.home {
            out = remove_paths_from(&out, home);
        }
        out = remove_paths_from(&out, "~/");
        out = remove_absolute_paths(&out);
        if let Some(user) = &self.user {
            out = replace_word(&out, user, "<user>");
        }
        for host in &self.hosts {
            out = replace_word(&out, host, "<host>");
        }
        out
    }
}

/// OpenFOAM's banner with the values of [`BANNER_REMOVED`] lines as
/// `<removed>`; a `Slaves :` list that follows on its own lines goes too.
fn remove_banner_values(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let key = line.split(':').next().unwrap_or("").trim();
        let removed = line.contains(':') && BANNER_REMOVED.contains(&key);
        if !removed {
            out.push_str(line);
            continue;
        }
        let colon = line.find(':').unwrap_or(line.len());
        out.push_str(&line[..=colon]);
        out.push_str(" <removed>");
        if line.ends_with('\n') {
            out.push('\n');
        }
        // `Slaves :` then a count, `(`, one line each, `)`.
        if line[colon + 1..].trim().is_empty() {
            let mut depth = 0i32;
            while let Some(next) = lines.peek() {
                let t = next.trim();
                let is_list =
                    depth > 0 || t == "(" || t.chars().all(|c| c.is_ascii_digit()) && !t.is_empty();
                if !is_list {
                    break;
                }
                if t == "(" {
                    depth += 1;
                } else if t == ")" {
                    depth -= 1;
                }
                lines.next();
                if depth == 0 && t == ")" {
                    break;
                }
            }
        }
    }
    out
}

/// Where a path starting at `start` ends. Quoted (`"…"`, `'…'`): at the
/// closing quote or the line's end, spaces included. Unquoted: at
/// whitespace, quotes, `)`, `,`, `;` or a sentence's `:`/`.`, carrying on
/// past a space when the next word goes on with folders (`My Studies/x`).
fn path_end(chars: &[char], start: usize) -> usize {
    let quote = start
        .checked_sub(1)
        .map(|i| chars[i])
        .filter(|c| matches!(c, '"' | '\''));
    let mut i = start;
    if let Some(quote) = quote {
        while i < chars.len() && chars[i] != quote && chars[i] != '\n' {
            i += 1;
        }
        return i;
    }
    loop {
        while i < chars.len()
            && !chars[i].is_whitespace()
            && !matches!(chars[i], '"' | '\'' | ')' | ',' | ';')
            && !(matches!(chars[i], ':' | '.')
                && chars.get(i + 1).is_none_or(|n| n.is_whitespace()))
        {
            i += 1;
        }
        // A space, then a word holding a `/` that is not a new path: the
        // same path, with a space in a folder name.
        if chars.get(i) == Some(&' ') {
            let word: String = chars[i + 1..]
                .iter()
                .take_while(|c| !c.is_whitespace())
                .collect();
            // Or the line's last word: a file name with a space in it
            // (`wing 2.stl`). Taking a word too many is safer than leaving
            // part of a name.
            let last_on_line = chars[i + 1 + word.chars().count()..]
                .iter()
                .take_while(|c| **c != '\n')
                .all(|c| c.is_whitespace());
            let new_path = word.starts_with('/') || word.starts_with('<');
            if !new_path && !word.is_empty() && (word.contains('/') || last_on_line) {
                i += 1;
                continue;
            }
        }
        return i;
    }
}

/// Every path starting with `prefix` (at a word's start) as `<path>`, with
/// everything below it.
fn remove_paths_from(text: &str, prefix: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let prefix: Vec<char> = prefix.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let at_start = i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        let matches = at_start && chars[i..].starts_with(&prefix);
        // `/srv/someone` but not `/srv/someoneelse`.
        let whole = matches
            && (prefix.last() == Some(&'/')
                || chars
                    .get(i + prefix.len())
                    .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-'))));
        if whole {
            i = path_end(&chars, i + prefix.len()).max(i + prefix.len());
            out.push_str("<path>");
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Every absolute path (`/` followed by a name, outside a `<…>` name) as
/// `<path>`.
fn remove_absolute_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let starts_path = c == '/'
            && chars
                .get(i + 1)
                .is_some_and(|n| n.is_alphanumeric() || *n == '.' || *n == '_')
            && (i == 0
                || !matches!(chars[i - 1], '>' | '~' | '/' | ':')
                    && !chars[i - 1].is_alphanumeric());
        if starts_path {
            i = path_end(&chars, i);
            out.push_str("<path>");
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// `word` replaced where it stands alone (not inside a longer name).
fn replace_word(text: &str, word: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(word) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + word.len()..].chars().next();
        let alone = !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
            && !after.is_some_and(|c| c.is_alphanumeric() || c == '_');
        out.push_str(&rest[..at]);
        out.push_str(if alone { with } else { word });
        rest = &rest[at + word.len()..];
    }
    out.push_str(rest);
    out
}

/// The issue form filled with `title` and `body` (cut to fit a link), for
/// the user to review and send in the browser.
pub fn draft_url(title: &str, body: &str) -> String {
    let body: String = body.chars().take(DRAFT_CHARS).collect();
    format!(
        "{ISSUE_FORM}?title={}&body={}",
        percent_encode(title),
        percent_encode(&body)
    )
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Whether an update check is due: once at start, then every
/// [`CHECK_EVERY`]; never while checks are off or without a channel.
pub fn check_due(
    enabled: bool,
    channel: Option<&str>,
    last: Option<SystemTime>,
    now: SystemTime,
) -> bool {
    if !enabled || channel.is_none() {
        return false;
    }
    match last {
        None => true,
        // A clock moved back counts as due, rather than never again.
        Some(last) => now
            .duration_since(last)
            .map_or(true, |since| since >= CHECK_EVERY),
    }
}

/// Whether release `latest` ("v0.2.0", "0.1.10") is newer than `current`
/// ("0.1.0"). Pre-release or unreadable versions are never offered.
pub fn is_newer(current: &str, latest: &str) -> bool {
    let parse = |v: &str| -> Option<Vec<u64>> {
        let v = v.trim().trim_start_matches(['v', 'V']);
        let parts: Option<Vec<u64>> = v.split('.').map(|p| p.parse().ok()).collect();
        parts.filter(|p| !p.is_empty() && p.len() <= 4)
    };
    match (parse(current), parse(latest)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            b > a
        }
        _ => false,
    }
}

/// The server a channel contacts, for the Security page ("api.github.com").
pub fn server(channel: &str) -> &str {
    channel
        .split_once("://")
        .map_or(channel, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(channel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrub() -> Scrub {
        Scrub::new(
            &[
                (Path::new("/srv/someone/studies/pipe"), "study folder"),
                (
                    Path::new("/srv/someone/studies/pipe/Design 1/Scenario 1"),
                    "case folder",
                ),
            ],
            Some(Path::new("/srv/someone")),
            Some("someone"),
        )
    }

    #[test]
    fn local_paths_and_the_user_name_are_removed() {
        let s = scrub();
        assert_eq!(
            s.apply(
                "Mesh failed in /srv/someone/studies/pipe/Design 1/Scenario 1/system/controlDict"
            ),
            "Mesh failed in <case folder>/system/controlDict"
        );
        assert_eq!(
            s.apply("Saved /srv/someone/studies/pipe/pipe.flc"),
            "Saved <study folder>/pipe.flc"
        );
        assert_eq!(
            s.apply("cannot open /data/x.stl: denied"),
            "cannot open <path>: denied"
        );
        assert_eq!(
            s.apply("user someone ran; someoneelse ran"),
            "user <user> ran; someoneelse ran"
        );
        // Not paths: units, ratios, a word with a slash.
        assert_eq!(
            s.apply("0.1 m/s and 3/4 and and/or"),
            "0.1 m/s and 3/4 and and/or"
        );
        // A URL keeps its host and path.
        assert_eq!(
            s.apply("see https://openfoam.org/download/"),
            "see https://openfoam.org/download/"
        );
        // A short or relative "home" or name removes nothing.
        let weak = Scrub::new(&[(Path::new("/"), "root")], Some(Path::new("/")), Some("a"));
        assert_eq!(weak.apply("a /x"), "a <path>");
    }

    #[test]
    fn everything_below_the_home_folder_is_removed() {
        let s = scrub();
        // The folder names below home say what the user works on.
        assert_eq!(
            s.apply("sourced /srv/someone/secret-project/bashrc"),
            "sourced <path>"
        );
        assert_eq!(s.apply("in ~/client-x/run, then"), "in <path>, then");
        assert_eq!(s.apply("home is /srv/someone."), "home is <path>.");
        // Paths with spaces, quoted or not.
        assert_eq!(
            s.apply("file \"/srv/a b/c d\" (/opt/openfoam14)"),
            "file \"<path>\" (<path>)"
        );
        assert_eq!(
            s.apply("cannot read /srv/someone/My Studies/wing 2/x.stl at line 3"),
            "cannot read <path> at line 3"
        );
        assert_eq!(s.apply("'/tmp/a b/c'"), "'<path>'");
        assert_eq!(
            s.apply("read /srv/someone/My Parts/wing 2.stl\nnext"),
            "read <path>\nnext"
        );
        // Inside the OpenFOAM installation only the part below it is kept,
        // even when the installation is in the home folder.
        let s = scrub().with_openfoam(Path::new("/srv/someone/OpenFOAM/OpenFOAM-14"));
        assert_eq!(
            s.apply("sourced /srv/someone/OpenFOAM/OpenFOAM-14/etc/bashrc"),
            "sourced <OpenFOAM>/etc/bashrc"
        );
    }

    #[test]
    fn the_openfoam_banner_loses_host_process_and_case() {
        let s = scrub().with_host(Some("workstation-7.example.lan"));
        let log = "Build  : 14-1234abcd\nExec   : foamRun -case /srv/someone/x\nDate   : Dec 02 2026\nHost   : \"workstation-7\"\nPID    : 41234\nI/O    : uncollated\nCase   : /srv/someone/My Studies/x\nnProcs : 2\nSlaves : \n1\n(\n\"workstation-7.41235\"\n)\n\nPstream initialised\nUser   : someone\nconnected to workstation-7.example.lan\n";
        assert_eq!(
            s.apply(log),
            "Build  : 14-1234abcd\nExec   : foamRun -case <path>\nDate   : Dec 02 2026\nHost   : <removed>\nPID    : <removed>\nI/O    : uncollated\nCase   : <removed>\nnProcs : 2\nSlaves : <removed>\n\nPstream initialised\nUser   : <removed>\nconnected to <host>\n"
        );
    }

    #[test]
    fn a_report_lists_versions_status_and_the_end_of_the_log() {
        let report = Report {
            fluidcraft: "0.1.0".into(),
            os: "linux x86_64".into(),
            openfoam: "openfoam.org OpenFOAM 14".into(),
            status:
                "Operation failed: blockMesh failed in /srv/someone/studies/pipe/Design 1/Scenario 1"
                    .into(),
            log: format!("{}\nFOAM FATAL ERROR in /srv/someone/x\n", "x".repeat(10_000)),
        };
        let text = report.text(&scrub());
        assert!(text.contains(
            "Fluidcraft: 0.1.0\nSystem: linux x86_64\nOpenFOAM: openfoam.org OpenFOAM 14\n"
        ));
        assert!(text.contains("Last status: Operation failed: blockMesh failed in <case folder>\n"));
        assert!(
            text.ends_with("FOAM FATAL ERROR in <path>\n"),
            "{}",
            &text[text.len() - 60..]
        );
        assert!(text.len() < 6400, "the log is cut to its end");
        assert!(!text.contains("/srv"));
        let quiet = Report {
            log: "  \n".into(),
            ..report
        };
        assert!(!quiet.text(&scrub()).contains("Log ("));
    }

    #[test]
    fn a_draft_link_fills_the_issue_form() {
        let url = draft_url("Mesh failed", "a b&c=d\n");
        assert_eq!(
            url,
            "https://github.com/daggerboardco/fluidcraft/issues/new?title=Mesh%20failed&body=a%20b%26c%3Dd%0A"
        );
        let long = draft_url("t", &"é".repeat(9000));
        assert!(long.len() < 5000 * 6 + 100, "the body is cut");
    }

    #[test]
    fn update_checks_run_at_start_then_daily_only_when_on_with_a_channel() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10 * 86_400);
        let channel = Some("https://example.invalid/releases/latest");
        assert!(!check_due(false, channel, None, now), "off by default");
        assert!(!check_due(true, None, None, now), "no channel");
        assert_eq!(RELEASE_CHANNEL, None, "no channel exists yet");
        assert!(check_due(true, channel, None, now), "at start");
        let hour_ago = now - Duration::from_secs(3600);
        assert!(!check_due(true, channel, Some(hour_ago), now));
        let day_ago = now - CHECK_EVERY;
        assert!(check_due(true, channel, Some(day_ago), now));
        let future = now + Duration::from_secs(3600);
        assert!(
            check_due(true, channel, Some(future), now),
            "clock moved back"
        );
        assert_eq!(
            server("https://api.github.com/repos/x/y/releases/latest"),
            "api.github.com"
        );
    }

    #[test]
    fn only_a_newer_release_is_offered() {
        assert!(is_newer("0.1.0", "v0.2.0"));
        assert!(is_newer("0.1.9", "0.1.10"));
        assert!(is_newer("0.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.2.0", "v0.1.9"));
        assert!(
            !is_newer("0.1.0", "v0.2.0-rc1"),
            "pre-releases are not offered"
        );
        assert!(!is_newer("0.1.0", "latest"));
    }
}
