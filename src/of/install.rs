//! Which OpenFOAM an installation folder holds, read from its `etc/bashrc`
//! without running anything, and where installations usually live.
//!
//! Distribution-specific detection stays behind the `of` boundary
//! (docs/adr/0001): this build writes openfoam.org release 14 cases.
use std::path::{Path, PathBuf};

/// The openfoam.org release this Fluidcraft writes cases for and is tested with.
pub const SUPPORTED_RELEASE: u32 = 14;

/// Where openfoam.org releases are downloaded.
pub const DOWNLOAD_URL: &str = "https://openfoam.org/download/";

/// The two independently developed OpenFOAM distributions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribution {
    /// The OpenFOAM Foundation's, openfoam.org (numbered releases: 14).
    Foundation,
    /// openfoam.com (dated releases: v2412).
    DotCom,
    Unknown,
}

impl Distribution {
    pub fn label(self) -> &'static str {
        match self {
            Self::Foundation => "openfoam.org",
            Self::DotCom => "openfoam.com",
            Self::Unknown => "an unrecognised OpenFOAM",
        }
    }
}

/// Whether this Fluidcraft can use an installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    Supported,
    /// It may work, but Fluidcraft has not been tested with it.
    NotVerified(String),
    Unsupported(String),
}

/// One OpenFOAM installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallInfo {
    /// The installation folder (the one holding `etc/bashrc`).
    pub root: PathBuf,
    pub bashrc: PathBuf,
    pub distribution: Distribution,
    /// `WM_PROJECT_VERSION`: "14", "dev", "v2412".
    pub version: Option<String>,
}

impl InstallInfo {
    /// Read the installation `bashrc` belongs to. Nothing is run.
    pub fn read(bashrc: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(bashrc).ok()?;
        let (distribution, version) = parse_bashrc(&text);
        let root = bashrc
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new("/"))
            .to_path_buf();
        Some(Self {
            root,
            bashrc: bashrc.to_path_buf(),
            distribution,
            version,
        })
    }

    /// "openfoam.org 14".
    pub fn name(&self) -> String {
        match &self.version {
            Some(version) => format!("{} {version}", self.distribution.label()),
            None => format!("{} (version unknown)", self.distribution.label()),
        }
    }

    pub fn support(&self) -> Support {
        support(self.distribution, self.version.as_deref())
    }
}

/// See [`InstallInfo::support`].
pub fn support(distribution: Distribution, version: Option<&str>) -> Support {
    let supported = SUPPORTED_RELEASE;
    match (distribution, version) {
        (Distribution::Foundation, Some(v)) => match v.parse::<u32>() {
            Ok(n) if n == supported => Support::Supported,
            Ok(n) if n > supported => Support::NotVerified(format!(
                "OpenFOAM {n} is newer than this Fluidcraft. It may work, but only OpenFOAM {supported} has been tested."
            )),
            Ok(n) => Support::Unsupported(format!(
                "OpenFOAM {n} is older than this Fluidcraft supports. Install OpenFOAM {supported}."
            )),
            Err(_) => Support::NotVerified(format!(
                "This is a development version ({v}). It may work, but only OpenFOAM {supported} has been tested."
            )),
        },
        (Distribution::DotCom, _) => Support::Unsupported(format!(
            "Fluidcraft does not support openfoam.com yet. Install openfoam.org OpenFOAM {supported}."
        )),
        _ => Support::Unsupported(format!(
            "Fluidcraft could not tell which OpenFOAM this is. It supports openfoam.org OpenFOAM {supported}."
        )),
    }
}

/// The distribution a bashrc names ([`site_distribution`]) and the
/// `WM_PROJECT_VERSION` it sets, read as text.
pub fn parse_bashrc(text: &str) -> (Distribution, Option<String>) {
    let version = text.lines().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let value = line.strip_prefix("WM_PROJECT_VERSION=")?;
        let value = value
            .split(|c: char| c.is_whitespace() || c == ';' || c == '#')
            .next()?
            .trim_matches(|c| c == '"' || c == '\'');
        // `${WM_PROJECT_VERSION:-…}` and other expansions are not a version.
        (!value.is_empty() && !value.contains('$')).then(|| value.to_owned())
    });
    // The website the installation names, never a guess from the version
    // number: the same reading About uses ([`detected_distribution`]).
    let distribution = site_distribution(text).unwrap_or(Distribution::Unknown);
    (distribution, version)
}

/// The OpenFOAM a case was solved with, as recorded in the case.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RanWith {
    /// The version the tools report: "14", "dev", "v2412".
    pub version: String,
    /// "openfoam.org" or "openfoam.com", as the installation names itself
    /// ([`detected_distribution`]); `None` when it doesn't say.
    #[serde(default)]
    pub distribution: Option<String>,
}

impl RanWith {
    pub fn new(version: String, distribution: Option<Distribution>) -> Self {
        Self {
            version,
            distribution: distribution.map(|d| d.label().to_owned()),
        }
    }

    /// "openfoam.org OpenFOAM 14".
    pub fn describe(&self) -> String {
        match &self.distribution {
            Some(distribution) => format!("{distribution} OpenFOAM {}", self.version),
            None => format!("OpenFOAM {} (distribution not detected)", self.version),
        }
    }
}

/// Where [`detected_distribution`] found the distribution.
pub const DETECTED_FROM: &str = "the website named in its etc/bashrc";

/// Most bytes of an installation's `etc/bashrc` read to find its website.
const BASHRC_LIMIT: u64 = 1 << 20;

/// The distribution an installation's own files name: the website in the
/// banner of `etc/bashrc` ("Website:  https://openfoam.org" or
/// "www.openfoam.com"), the first one named. `None` when neither is named;
/// the version number is not used.
pub fn site_distribution(text: &str) -> Option<Distribution> {
    text.lines().find_map(|line| {
        let lower = line.to_ascii_lowercase();
        match (lower.find("openfoam.org"), lower.find("openfoam.com")) {
            (Some(org), Some(com)) if com < org => Some(Distribution::DotCom),
            (Some(_), _) => Some(Distribution::Foundation),
            (None, Some(_)) => Some(Distribution::DotCom),
            (None, None) => None,
        }
    })
}

/// The distribution of the installation in `project_dir` (`WM_PROJECT_DIR`),
/// read from its `etc/bashrc` without running anything (see
/// [`site_distribution`]). `None` when the file can't be read, is a link,
/// or names no website.
pub fn detected_distribution(project_dir: &Path) -> Option<Distribution> {
    use std::io::Read;
    let bashrc = project_dir.join("etc/bashrc");
    if !std::fs::symlink_metadata(&bashrc).ok()?.is_file() {
        return None;
    }
    let mut text = Vec::new();
    std::fs::File::open(&bashrc)
        .ok()?
        .take(BASHRC_LIMIT)
        .read_to_end(&mut text)
        .ok()?;
    site_distribution(&String::from_utf8_lossy(&text))
}

/// The `etc/bashrc` a chosen folder means: the installation folder itself,
/// its `etc` folder, or a folder holding exactly one installation
/// (`~/OpenFOAM` with `OpenFOAM-14` inside).
pub fn bashrc_in(chosen: &Path) -> Option<PathBuf> {
    if chosen.is_file() {
        return (chosen.file_name()? == "bashrc").then(|| chosen.to_path_buf());
    }
    for candidate in [chosen.join("etc/bashrc"), chosen.join("bashrc")] {
        if candidate.is_file() && candidate.parent().is_some_and(|p| p.ends_with("etc")) {
            return Some(candidate);
        }
    }
    let mut inside: Vec<PathBuf> = std::fs::read_dir(chosen)
        .ok()?
        .take(MAX_ENTRIES)
        .filter_map(|entry| Some(entry.ok()?.path().join("etc/bashrc")))
        .filter(|bashrc| bashrc.is_file())
        .collect();
    // Several installations: leave the choice to the user.
    (inside.len() == 1).then(|| inside.remove(0))
}

/// Whether a folder name looks like an OpenFOAM installation.
fn looks_like_install(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("openfoam")
}

/// How deep below the home folder installations are looked for, and how
/// many folders at most are opened there.
const HOME_DEPTH: usize = 3;
const HOME_FOLDERS: usize = 4000;

/// Installation folders in the usual places: `/opt/openfoamN`,
/// `/opt/OpenFOAM/OpenFOAM-N`, `/usr/lib/openfoam/…`, and source builds
/// under the home folder (`~/OpenFOAM/OpenFOAM-14`, or a few levels deeper).
/// Hidden folders and links are not followed. Newest openfoam.org first.
pub fn scan(home: Option<&Path>) -> Vec<InstallInfo> {
    scan_in(&[Path::new("/opt"), Path::new("/usr/lib/openfoam")], home)
}

/// [`scan`] with the system folders given (tests).
pub fn scan_in(system: &[&Path], home: Option<&Path>) -> Vec<InstallInfo> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut add = |root: &Path| {
        let bashrc = root.join("etc/bashrc");
        if bashrc.is_file() && !found.contains(&bashrc) {
            found.push(bashrc);
        }
    };
    for base in system {
        let dev = device(base);
        for child in children(base, dev) {
            let name = child.file_name().unwrap_or_default().to_string_lossy();
            if looks_like_install(&name) {
                add(&child);
                for grandchild in children(&child, dev) {
                    add(&grandchild);
                }
            }
        }
    }
    if let Some(home) = home {
        let dev = device(home);
        let mut queue = std::collections::VecDeque::from([(home.to_path_buf(), 0)]);
        let mut opened = 0;
        while let Some((dir, depth)) = queue.pop_front() {
            if opened >= HOME_FOLDERS {
                break;
            }
            opened += 1;
            for child in children(&dir, dev) {
                let name = child.file_name().unwrap_or_default().to_string_lossy();
                if name.starts_with('.') {
                    continue;
                }
                if looks_like_install(&name) {
                    add(&child);
                }
                if depth + 1 < HOME_DEPTH {
                    queue.push_back((child, depth + 1));
                }
            }
        }
    }
    let mut installs: Vec<InstallInfo> =
        found.iter().filter_map(|b| InstallInfo::read(b)).collect();
    installs.sort_by_key(|install| {
        let release = install
            .version
            .as_deref()
            .and_then(|v| v.parse::<u32>().ok());
        (
            install.distribution != Distribution::Foundation,
            std::cmp::Reverse(release.unwrap_or(0)),
            install.root.clone(),
        )
    });
    installs
}

/// Most entries read from one folder while scanning.
const MAX_ENTRIES: usize = 1000;

/// The device a path is on, to keep a scan on one filesystem.
fn device(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|m| m.dev())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// The real folders directly inside `dir`, links left out: at most
/// [`MAX_ENTRIES`] entries are read, and with `dev` only folders on that
/// filesystem are kept (a network or removable mount is not walked).
fn children(dir: &Path, dev: Option<u64>) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .take(MAX_ENTRIES)
        .filter_map(|entry| {
            let entry = entry.ok()?;
            if !entry.file_type().ok()?.is_dir() {
                return None;
            }
            let path = entry.path();
            match dev {
                Some(dev) if device(&path) != Some(dev) => None,
                _ => Some(path),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORG: &str = "#  \\\\    /   O peration     | Website:  https://openfoam.org\nexport WM_PROJECT=OpenFOAM\nexport WM_PROJECT_VERSION=14\n";

    fn install(root: &Path, text: &str) -> PathBuf {
        std::fs::create_dir_all(root.join("etc")).unwrap();
        std::fs::write(root.join("etc/bashrc"), text).unwrap();
        root.join("etc/bashrc")
    }

    #[test]
    fn bashrc_text_names_the_distribution_and_version() {
        assert_eq!(
            parse_bashrc(ORG),
            (Distribution::Foundation, Some("14".into()))
        );
        let com = "# www.openfoam.com\nexport WM_PROJECT_VERSION=v2412\n";
        assert_eq!(
            parse_bashrc(com),
            (Distribution::DotCom, Some("v2412".into()))
        );
        assert_eq!(
            parse_bashrc("WM_PROJECT_VERSION=\"dev\" # comment\n"),
            (Distribution::Unknown, Some("dev".into())),
            "no website named: the version alone says nothing"
        );
        assert_eq!(
            parse_bashrc("export WM_PROJECT_VERSION=${X:-1}\n"),
            (Distribution::Unknown, None)
        );
    }

    #[test]
    fn a_version_alone_names_no_distribution() {
        // One reading of the installation: the website its bashrc names, as
        // About and the installation list both show.
        let v2406 = "#!/bin/sh\nexport WM_PROJECT=OpenFOAM\nexport WM_PROJECT_VERSION=v2406\n";
        assert_eq!(
            parse_bashrc(v2406),
            (Distribution::Unknown, Some("v2406".into()))
        );
        let both = "# www.openfoam.com (formerly openfoam.org)\nexport WM_PROJECT_VERSION=v2406\n";
        assert_eq!(parse_bashrc(both).0, site_distribution(both).unwrap());
        assert_eq!(
            parse_bashrc("export WM_PROJECT_VERSION=v24\n"),
            (Distribution::Unknown, Some("v24".into())),
            "not a dated release"
        );
        assert!(matches!(
            support(Distribution::DotCom, Some("v2406")),
            Support::Unsupported(_)
        ));
    }

    #[test]
    fn a_folder_is_read_up_to_its_entry_limit() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        for i in 0..MAX_ENTRIES + 5 {
            std::fs::create_dir(root.path().join(format!("d{i}")))?;
        }
        assert_eq!(children(root.path(), None).len(), MAX_ENTRIES);
        Ok(())
    }

    #[test]
    fn only_openfoam_org_14_is_supported() {
        let org = |v: &str| support(Distribution::Foundation, Some(v));
        assert_eq!(org("14"), Support::Supported);
        assert!(matches!(org("15"), Support::NotVerified(_)));
        assert!(matches!(org("dev"), Support::NotVerified(_)));
        assert!(matches!(org("12"), Support::Unsupported(_)));
        assert!(matches!(
            support(Distribution::DotCom, Some("v2412")),
            Support::Unsupported(_)
        ));
        assert!(matches!(
            support(Distribution::Unknown, None),
            Support::Unsupported(_)
        ));
    }

    #[test]
    fn a_chosen_folder_finds_its_bashrc() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let of14 = root.path().join("OpenFOAM/OpenFOAM-14");
        let bashrc = install(&of14, ORG);
        assert_eq!(bashrc_in(&of14), Some(bashrc.clone()));
        assert_eq!(bashrc_in(&of14.join("etc")), Some(bashrc.clone()));
        assert_eq!(bashrc_in(&bashrc), Some(bashrc.clone()));
        // The parent with a single installation inside.
        assert_eq!(
            bashrc_in(&root.path().join("OpenFOAM")),
            Some(bashrc.clone())
        );
        install(&root.path().join("OpenFOAM/OpenFOAM-13"), ORG);
        assert_eq!(bashrc_in(&root.path().join("OpenFOAM")), None, "ambiguous");
        assert_eq!(bashrc_in(root.path()), None);
        let info = InstallInfo::read(&bashrc).unwrap();
        assert_eq!(info.root, of14);
        assert_eq!(info.name(), "openfoam.org 14");
        assert_eq!(info.support(), Support::Supported);
        Ok(())
    }

    #[test]
    fn scan_finds_system_and_home_builds_newest_first() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let opt = root.path().join("opt");
        let home = root.path().join("home");
        install(&opt.join("openfoam13"), "export WM_PROJECT_VERSION=13\n");
        install(
            &opt.join("OpenFOAM/OpenFOAM-12"),
            "export WM_PROJECT_VERSION=12\n",
        );
        install(&opt.join("unrelated"), ORG);
        install(&home.join("OpenFOAM/OpenFOAM-14"), ORG);
        install(&home.join("work/OpenFoam/OpenFOAM-14"), ORG);
        install(&home.join("a/b/c/OpenFOAM-14"), ORG); // too deep
        install(&home.join(".cache/OpenFOAM-14"), ORG); // hidden
        let found = scan_in(&[&opt], Some(&home));
        let roots: Vec<_> = found
            .iter()
            .map(|i| i.root.strip_prefix(root.path()).unwrap().to_owned())
            .collect();
        assert_eq!(
            roots,
            [
                PathBuf::from("home/OpenFOAM/OpenFOAM-14"),
                PathBuf::from("home/work/OpenFoam/OpenFOAM-14"),
                PathBuf::from("opt/openfoam13"),
                PathBuf::from("opt/OpenFOAM/OpenFOAM-12"),
            ]
        );
        Ok(())
    }

    #[test]
    fn the_installation_names_its_distribution_by_its_website() -> anyhow::Result<()> {
        assert_eq!(site_distribution(ORG), Some(Distribution::Foundation));
        let com = "#   \\\\  /    A nd           | www.openfoam.com\n#     Copyright (C) 2011-2016 OpenFOAM Foundation\nexport WM_PROJECT_VERSION=v2412\n";
        assert_eq!(site_distribution(com), Some(Distribution::DotCom));
        // The version number alone says nothing: no website, no distribution.
        assert_eq!(site_distribution("export WM_PROJECT_VERSION=v2412\n"), None);
        assert_eq!(site_distribution("export WM_PROJECT_VERSION=14\n"), None);
        // The first website named wins, also within one line.
        assert_eq!(
            site_distribution("# www.openfoam.com (formerly openfoam.org)\n"),
            Some(Distribution::DotCom)
        );
        let root = crate::test_dirs::tempdir()?;
        let of14 = root.path().join("OpenFOAM-14");
        install(&of14, ORG);
        assert_eq!(detected_distribution(&of14), Some(Distribution::Foundation));
        let v2412 = root.path().join("OpenFOAM-v2412");
        install(&v2412, com);
        assert_eq!(detected_distribution(&v2412), Some(Distribution::DotCom));
        assert_eq!(detected_distribution(root.path()), None, "no etc/bashrc");
        let bare = root.path().join("bare");
        install(&bare, "export WM_PROJECT_VERSION=14\n");
        assert_eq!(detected_distribution(&bare), None, "no website named");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_bashrc_is_not_read_for_the_distribution() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let real = root.path().join("real");
        let bashrc = install(&real, ORG);
        let linked = root.path().join("linked");
        std::fs::create_dir_all(linked.join("etc"))?;
        std::os::unix::fs::symlink(&bashrc, linked.join("etc/bashrc"))?;
        assert_eq!(detected_distribution(&linked), None);
        Ok(())
    }
}
