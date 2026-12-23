//! Small things the window remembers between runs: today's focus, the selected
//! project and the user's own notes. Kept in `homebase-state.json` next to the app, apart
//! from projects.toml so the list file is never rewritten.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const STATE_FILE: &str = "homebase-state.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiState {
    /// Name of today's focus project.
    pub focus: Option<String>,
    /// Name of the project open on the right.
    pub selected: Option<String>,
    /// the user's own notes, by project name.
    pub notes: BTreeMap<String, String>,
    /// Show the Done and Idea groups.
    pub show_done: bool,
    /// The look picked with the theme button. None: Emerald.
    pub theme: Option<String>,
    /// The page open last (Projects, For you, Activity, AIs).
    pub page: Option<String>,
    /// The quick tour was finished or skipped.
    pub guide_seen: bool,
    /// Where the window was when it closed.
    pub window: Option<WindowPlace>,
}

/// The window's place on the desktop.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WindowPlace {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
    /// Windows display scaling it was measured at.
    pub scale: f32,
}

impl WindowPlace {
    pub fn is_sane(&self) -> bool {
        [self.x, self.y, self.w, self.h, self.scale]
            .iter()
            .all(|v| v.is_finite())
            && (300.0..20_000.0).contains(&self.w)
            && (300.0..20_000.0).contains(&self.h)
            && (0.5..=8.0).contains(&self.scale)
    }
}

/// How loading went, so a damaged file never gets silently replaced by an empty one.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadOutcome {
    Fine,
    /// No file yet (first run).
    NoFile,
    /// The file was damaged. It was set aside under this name and a fresh one started.
    SetAside(PathBuf),
    /// The file couldn't be read (locked, offline). Saving is turned off so it isn't
    /// overwritten.
    Unreadable(String),
}

pub fn state_path(base: &Path) -> PathBuf {
    base.join(STATE_FILE)
}

impl UiState {
    pub fn load(base: &Path) -> (UiState, LoadOutcome) {
        let path = state_path(base);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (UiState::default(), LoadOutcome::NoFile);
            }
            Err(e) => return (UiState::default(), LoadOutcome::Unreadable(e.to_string())),
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        match serde_json::from_str(text) {
            Ok(s) => (s, LoadOutcome::Fine),
            Err(_) => {
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                let aside = base.join(format!("homebase-state.bad-{stamp}.json"));
                match std::fs::rename(&path, &aside) {
                    Ok(()) => (UiState::default(), LoadOutcome::SetAside(aside)),
                    Err(e) => (UiState::default(), LoadOutcome::Unreadable(e.to_string())),
                }
            }
        }
    }

    pub fn save(&self, base: &Path) -> std::io::Result<()> {
        let mut clean = self.clone();
        clean.notes.retain(|_, v| !v.trim().is_empty());
        let text = serde_json::to_string_pretty(&clean).map_err(std::io::Error::other)?;
        crate::fsutil::write_atomic(&state_path(base), &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_bad_file_is_set_aside() {
        let d = std::env::temp_dir().join(format!("hb-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(UiState::load(&d).1, LoadOutcome::NoFile);
        let mut s = UiState {
            focus: Some("Beta".into()),
            ..Default::default()
        };
        s.notes.insert("Beta".into(), "check map".into());
        s.notes.insert("Empty".into(), "   ".into());
        s.save(&d).unwrap();
        let (back, how) = UiState::load(&d);
        assert_eq!(how, LoadOutcome::Fine);
        assert_eq!(back.focus.as_deref(), Some("Beta"));
        assert_eq!(back.notes.len(), 1);
        // A file from version 1.1.0 (no page or window in it) still loads.
        std::fs::write(
            state_path(&d),
            r#"{"focus":"Beta","notes":{},"show_done":true}"#,
        )
        .unwrap();
        let (old, how) = UiState::load(&d);
        assert_eq!((how, old.window), (LoadOutcome::Fine, None));
        assert!(old.show_done);
        assert!(!WindowPlace::default().is_sane());
        std::fs::write(state_path(&d), "garbage").unwrap();
        let (fresh, how) = UiState::load(&d);
        assert_eq!(fresh, UiState::default());
        match how {
            LoadOutcome::SetAside(p) => assert_eq!(std::fs::read_to_string(p).unwrap(), "garbage"),
            other => panic!("{other:?}"),
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
