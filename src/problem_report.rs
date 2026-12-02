//! Problem reports and update checks (#121).
//!
//! A problem report is plain text the user sees in full before it goes
//! anywhere: the versions, the last status and the operation's log, with
//! local paths removed. Where it goes is a setting: a private report (no
//! private address exists yet, so it is copied by hand) or a public GitHub
//! draft (the issue form opened in the browser, filled in, sent by the user).
//!
//! Update checks stay off until the user turns them on, and run only against
//! a release channel; none exists yet ([`RELEASE_CHANNEL`] is `None`), so
//! nothing here contacts a server.
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Where public drafts are filed.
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
    /// A public GitHub issue draft, opened in the browser to review and send.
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
    /// The report as the user sees and sends it, local paths removed.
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

/// Removes local paths and the user's name from report text.
#[derive(Clone, Debug, Default)]
pub struct Scrub {
    /// Folders replaced by a name for what they are, longest first:
    /// ("/srv/someone/studies/pipe", "<study folder>").
    named: Vec<(String, String)>,
    home: Option<String>,
    user: Option<String>,
}

impl Scrub {
    /// `named`: folders to call by what they are (the case folder, the
    /// study folder); `home` becomes `~`; `user`, the login name, is
    /// replaced wherever it appears as a word.
    pub fn new(named: &[(&Path, &str)], home: Option<&Path>, user: Option<&str>) -> Self {
        let mut named: Vec<(String, String)> = named
            .iter()
            .filter(|(path, _)| path.is_absolute() && path.components().count() > 1)
            .map(|(path, name)| {
                (
                    path.to_string_lossy().trim_end_matches('/').to_owned(),
                    format!("<{name}>"),
                )
            })
            .collect();
        named.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        Self {
            named,
            home: home
                .filter(|h| h.is_absolute() && h.components().count() > 1)
                .map(|h| h.to_string_lossy().trim_end_matches('/').to_owned()),
            user: user.filter(|u| u.len() >= 2).map(str::to_owned),
        }
    }

    /// `text` with the named folders, the home folder, every other absolute
    /// path and the user's name taken out.
    pub fn apply(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (path, name) in &self.named {
            out = out.replace(path.as_str(), name);
        }
        if let Some(home) = &self.home {
            out = out.replace(home.as_str(), "~");
        }
        let out = remove_absolute_paths(&out);
        match &self.user {
            Some(user) => replace_word(&out, user, "<user>"),
            None => out,
        }
    }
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
            while i < chars.len()
                && !chars[i].is_whitespace()
                && !matches!(chars[i], '"' | '\'' | ')' | ',' | ';')
                // A colon or full stop that ends a sentence is not the path's.
                && !(matches!(chars[i], ':' | '.')
                    && chars.get(i + 1).is_none_or(|n| n.is_whitespace()))
            {
                i += 1;
            }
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
            s.apply("sourced /srv/someone/OpenFOAM/OpenFOAM-14/etc/bashrc"),
            "sourced ~/OpenFOAM/OpenFOAM-14/etc/bashrc"
        );
        assert_eq!(
            s.apply("cannot open /data/x.stl: denied"),
            "cannot open <path>: denied"
        );
        assert_eq!(
            s.apply("file \"/srv/a b\" (/opt/openfoam14)"),
            "file \"<path> b\" (<path>)"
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
            text.ends_with("FOAM FATAL ERROR in ~/x\n"),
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
