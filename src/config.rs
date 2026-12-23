//! The project list: `projects.toml`, a plain file the user (or Claude Code) edits by hand.
//!
//! The app only reads this file. It never rewrites it, so comments and the order of
//! projects stay exactly as written.

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Name of the project list file, kept next to the app.
pub const PROJECTS_FILE: &str = "projects.toml";

/// The whole `projects.toml` file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectList {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default, rename = "project")]
    pub projects: Vec<Project>,
}

/// App-wide settings from the `[settings]` table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// the user's notes hub folder, opened by the "Projects Hub" button.
    #[serde(default)]
    pub hub: String,
    /// Folder where other tools drop news files.
    /// A relative path is relative to the app's own folder.
    #[serde(default = "default_inbox")]
    pub inbox: String,
    /// How often (in seconds) the app looks for changed status files. Minimum 10.
    #[serde(default = "default_refresh")]
    pub refresh_seconds: u64,
    /// Write `homebase-snapshot.json` (every project and its status) for other tools to read.
    #[serde(default = "default_true")]
    pub write_snapshot: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hub: String::new(),
            inbox: default_inbox(),
            refresh_seconds: default_refresh(),
            write_snapshot: true,
        }
    }
}

fn default_inbox() -> String {
    "inbox".to_owned()
}
fn default_refresh() -> u64 {
    30
}
fn default_true() -> bool {
    true
}

/// Where a project stands, set by hand in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Being worked on now.
    #[default]
    Active,
    /// Stuck on someone or something (see `waiting_on`).
    Waiting,
    /// Put down on purpose. Comes back later.
    Paused,
    /// Finished.
    Done,
    /// Only an idea so far.
    Idea,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Active => "Active",
            State::Waiting => "Waiting",
            State::Paused => "Paused",
            State::Done => "Done",
            State::Idea => "Idea",
        }
    }

    /// Order of the groups in the list.
    pub fn sort_rank(self) -> u8 {
        match self {
            State::Active => 0,
            State::Waiting => 1,
            State::Paused => 2,
            State::Idea => 3,
            State::Done => 4,
        }
    }

    pub const ALL: [State; 5] = [
        State::Active,
        State::Waiting,
        State::Paused,
        State::Idea,
        State::Done,
    ];
}

/// One extra place to open from a project (a notes folder, a second app, a handoff file).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub name: String,
    pub path: String,
}

/// One `[[project]]` entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Name shown in the list. Must be unique.
    pub name: String,
    /// One line on what the project is.
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub state: State,
    /// Who or what it waits on, when `state = "waiting"` (or why it is paused).
    #[serde(default)]
    pub waiting_on: String,
    /// The project's main folder.
    #[serde(default)]
    pub folder: String,
    /// This project's folder in the shared notes hub (HANDOFF.md and STATUS.md live
    /// here). Checked before `folder`.
    #[serde(default)]
    pub notes_folder: String,
    /// The hand-off note to read. Empty: the app looks for HANDOFF.md in the notes
    /// folder, then the project folder.
    #[serde(default)]
    pub handoff_file: String,
    /// The status note to read. Empty: the app looks in the folder for a usual name.
    #[serde(default)]
    pub status_file: String,
    /// The program to start with the Start button (.exe, .bat, .pyw, .lnk or any file).
    #[serde(default)]
    pub app: String,
    /// Next step written by hand. Used when the status note has none.
    #[serde(default)]
    pub next: String,
    /// Extra places to open.
    #[serde(default)]
    pub links: Vec<Link>,
    /// Warn when files in `folder` changed long after the hand-off note. Turn off for
    /// a folder shared by several projects.
    #[serde(default = "default_true")]
    pub check_handoff_age: bool,
}

/// A project list that failed to load, with a plain-words reason.
#[derive(Debug, Clone)]
pub struct LoadError {
    pub message: String,
}

impl ProjectList {
    /// Read and check the list.
    pub fn load(path: &Path) -> Result<ProjectList, LoadError> {
        let text = std::fs::read_to_string(path).map_err(|e| LoadError {
            message: format!("Could not read {}: {e}", path.display()),
        })?;
        Self::parse(&text)
    }

    /// Parse and check the text of a list.
    pub fn parse(text: &str) -> Result<ProjectList, LoadError> {
        // A UTF-8 byte order mark (Notepad can add one) is not part of the TOML.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let list: ProjectList = toml::from_str(text).map_err(|e| LoadError {
            message: plain_toml_error(text, &e),
        })?;
        // "D:\Projects" in double quotes turns \r into a hidden character instead of
        // failing. Catch that so a path never quietly points nowhere.
        let bad_path = |s: &str| s.chars().any(char::is_control);
        for (field, value) in [("hub", &list.settings.hub), ("inbox", &list.settings.inbox)] {
            if bad_path(value) {
                return Err(LoadError {
                    message: format!(
                        "The {field} path in [settings] has a hidden character. Write Windows paths in single quotes, like 'D:\\Projects'."
                    ),
                });
            }
        }
        for p in &list.projects {
            let mut fields = vec![
                ("folder", p.folder.as_str()),
                ("notes_folder", p.notes_folder.as_str()),
                ("handoff_file", p.handoff_file.as_str()),
                ("status_file", p.status_file.as_str()),
                ("app", p.app.as_str()),
            ];
            fields.extend(p.links.iter().map(|l| ("links", l.path.as_str())));
            for (field, value) in fields {
                if bad_path(value) {
                    return Err(LoadError {
                        message: format!(
                            "The {field} path of \"{}\" has a hidden character. Write Windows paths in single quotes, like 'D:\\Projects'.",
                            p.name
                        ),
                    });
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        for p in &list.projects {
            if p.name.trim().is_empty() {
                return Err(LoadError {
                    message: "A project has an empty name. Every [[project]] needs name = \"...\"."
                        .to_owned(),
                });
            }
            if !seen.insert(p.name.trim().to_lowercase()) {
                return Err(LoadError {
                    message: format!(
                        "Two projects are named \"{}\". Each name must be different.",
                        p.name
                    ),
                });
            }
        }
        Ok(list)
    }
}

fn plain_toml_error(text: &str, e: &toml::de::Error) -> String {
    let line = e.span().map(|s| {
        let end = s.start.min(text.len());
        text.as_bytes()[..end]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            + 1
    });
    let reason = e.message().trim().to_owned();
    let hint = if reason.contains("escape") {
        " Tip: write Windows paths in single quotes, like 'D:\\Projects'."
    } else {
        ""
    };
    match line {
        Some(n) => format!("projects.toml has a mistake on line {n}: {reason}.{hint}"),
        None => format!("projects.toml has a mistake: {reason}.{hint}"),
    }
}

/// Turn a path from the list into a real path.
///
/// Understands `%USERPROFILE%`-style variables, `~\` for the home folder, and paths
/// relative to the app's folder. Returns `None` for an empty entry.
pub fn expand_path(raw: &str, base_dir: &Path) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches('"').trim();
    if raw.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);

    if let Some(tail) = out.strip_prefix("~\\").or_else(|| out.strip_prefix("~/"))
        && let Some(home) = home_dir()
    {
        return Some(home.join(tail));
    }
    let p = PathBuf::from(&out);
    if is_absolute_any(&out) {
        Some(p)
    } else {
        Some(base_dir.join(p))
    }
}

/// Absolute on Windows (`C:\`, `\\server`) or on Linux (`/`), whatever this build runs on,
/// so the same list reads the same in tests.
fn is_absolute_any(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with('/')
        || s.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && (b[2] == b'\\' || b[2] == b'/'))
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_example_list() {
        let list = ProjectList::parse(crate::defaults::DEFAULT_PROJECTS_TOML).unwrap();
        assert!(list.projects.is_empty());
    }

    #[test]
    fn single_quoted_windows_paths_work() {
        let t = "[[project]]\nname = 'A'\nfolder = 'D:\\Projects\\Pixel game'\n";
        let l = ProjectList::parse(t).unwrap();
        assert_eq!(l.projects[0].folder, "D:\\Projects\\Pixel game");
    }

    #[test]
    fn double_quoted_backslash_gets_a_tip() {
        // \O is not a TOML escape: a parse error with the line and a tip.
        let t = "[[project]]\nname = \"A\"\nfolder = \"D:\\Beta Studio\"\n";
        let e = ProjectList::parse(t).unwrap_err();
        assert!(e.message.contains("line 3"), "{}", e.message);
        assert!(e.message.contains("single quotes"), "{}", e.message);
        // \r IS an escape, so this parses into a hidden character: still refused.
        let t = "[[project]]\nname = \"A\"\nfolder = \"D:\\Projects\"\n";
        let e = ProjectList::parse(t).unwrap_err();
        assert!(e.message.contains("single quotes"), "{}", e.message);
        let t = "[settings]\nhub = \"D:\\tools\"\n";
        assert!(ProjectList::parse(t).is_err());
    }

    #[test]
    fn duplicate_names_are_refused() {
        let t = "[[project]]\nname='A'\n[[project]]\nname='a'\n";
        assert!(ProjectList::parse(t).is_err());
    }

    #[test]
    fn unknown_key_is_refused() {
        let t = "[[project]]\nname='A'\nfoldr='x'\n";
        let e = ProjectList::parse(t).unwrap_err();
        assert!(e.message.contains("line"), "{}", e.message);
    }

    #[test]
    fn bom_is_ignored() {
        let t = "\u{feff}[[project]]\nname='A'\n";
        assert!(ProjectList::parse(t).is_ok());
    }

    #[test]
    fn expands_variables_and_relative_paths() {
        // SAFETY: test-only, single variable no other test reads.
        unsafe { std::env::set_var("HB_TEST_VAR", "/tmp/x") };
        let base = Path::new("/base");
        assert_eq!(
            expand_path("%HB_TEST_VAR%/y", base).unwrap(),
            PathBuf::from("/tmp/x/y")
        );
        assert_eq!(
            expand_path("inbox", base).unwrap(),
            PathBuf::from("/base/inbox")
        );
        assert_eq!(
            expand_path("D:\\Projects", base).unwrap(),
            PathBuf::from("D:\\Projects")
        );
        assert_eq!(expand_path("  ", base), None);
        // Unknown variable stays as written instead of vanishing.
        assert_eq!(
            expand_path("%NOPE_HB_X%/a", Path::new("/")).unwrap(),
            PathBuf::from("/%NOPE_HB_X%/a")
        );
        assert_eq!(
            expand_path("50% done", base).unwrap(),
            PathBuf::from("/base/50% done")
        );
    }
}
