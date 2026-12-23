//! HANDOFF.md: the short "where we left off" note every AI (Claude, ChatGPT, any other) reads
//! first and updates last, so the user can jump between them and the next one keeps going.
//!
//! The note starts with plain `Key: value` lines (see `02 HANDOFF TEMPLATE.md` in the
//! hub). Reading stops at the first `##` heading, so free notes below never count.
//! Read-only: Home Base never writes a hand-off note.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Usual places for the hand-off note, checked in each of a project's folders.
pub const HANDOFF_CANDIDATES: &[&str] = &[
    "HANDOFF.md",
    "00 Overview/HANDOFF.md",
    "00 HANDOFF.md",
    "Handoff.md",
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Handoff {
    pub last_worked_by: String,
    pub when: String,
    pub doing: String,
    pub last_step: String,
    pub next_step: String,
    pub open_questions: Vec<String>,
    pub dont: String,
    /// Who is working on it right now (empty when nobody is).
    pub working_now: String,
    /// The step that one is on, and when it checked in (`homebase start --step`).
    pub step_now: String,
    pub checked_in: String,
    pub files_touched: String,
    /// Path of the project's STATUS.md checklist, when the note names one.
    pub status_checklist: String,
}

impl Handoff {
    pub fn is_empty(&self) -> bool {
        *self == Handoff::default()
    }
}

/// First hand-off note found in the given folders (explicit path wins).
pub fn find_handoff(explicit: Option<&Path>, folders: &[&Path]) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    for f in folders {
        for name in HANDOFF_CANDIDATES {
            let p = f.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub(crate) fn is_blank(v: &str) -> bool {
    let l = v.trim().trim_end_matches(['.', '!']).trim().to_lowercase();
    l.is_empty()
        || matches!(
            l.as_str(),
            "" | "-"
                | "none"
                | "(none)"
                | "n/a"
                | "nothing"
                | "..."
                | "nobody"
                | "no one"
                | "(nobody)"
                | "no"
                | "free"
                | "idle"
        )
}

/// Read the `Key: value` lines. Unknown keys and the free notes below are ignored.
pub fn parse_handoff(text: &str) -> Handoff {
    let mut h = Handoff::default();
    let mut in_questions = false;
    for raw in text.lines() {
        let t = raw.trim();
        if t.starts_with("##") {
            // The free notes start here.
            break;
        }
        if t.starts_with("# ") || t == "#" {
            in_questions = false;
            continue;
        }
        // Bullets under "Open questions:" belong to it.
        if in_questions {
            let numbered = {
                let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
                (d > 0 && d < 4)
                    .then(|| {
                        t[d..]
                            .strip_prefix(". ")
                            .or_else(|| t[d..].strip_prefix(") "))
                    })
                    .flatten()
            };
            if let Some(q) = t
                .strip_prefix("- ")
                .or_else(|| t.strip_prefix("* "))
                .or(numbered)
            {
                let q = crate::status::clean_long(q);
                if !is_blank(&q) {
                    h.open_questions.push(q);
                }
                continue;
            }
            if t.is_empty() {
                continue;
            }
            in_questions = false;
        }
        let line = t.trim_start_matches(['-', '*', ' ']);
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = crate::status::clean_inline(key)
            .to_lowercase()
            .replace(['\u{2019}', '\u{2018}'], "'");
        let value = crate::status::clean_long(value);
        let set = |slot: &mut String| {
            if !is_blank(&value) && slot.is_empty() {
                *slot = value.clone();
            }
        };
        match key.as_str() {
            "last worked by" | "worked by" | "who" | "last ai" => set(&mut h.last_worked_by),
            "when" | "last worked" | "date" | "updated" => set(&mut h.when),
            "doing" | "working on" | "what we were doing" => set(&mut h.doing),
            "last step finished" | "last step" | "done last" => set(&mut h.last_step),
            "next step" | "next" | "exact next step" => set(&mut h.next_step),
            "don't" | "dont" | "do not" | "avoid" => set(&mut h.dont),
            "working now" | "working on it now" | "claimed by" => set(&mut h.working_now),
            "step now" | "current step" => set(&mut h.step_now),
            "checked in" => set(&mut h.checked_in),
            "files touched" | "files" | "files changed" => set(&mut h.files_touched),
            "status checklist" | "status file" | "checklist" => set(&mut h.status_checklist),
            "open questions" | "questions" | "open question" => {
                in_questions = true;
                if !is_blank(&value) {
                    h.open_questions.push(value);
                }
            }
            _ => {}
        }
    }
    h
}

/// Folders skipped when looking for changes newer than the hand-off note.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    "build",
    "dist",
    "Output",
    "output",
    "bin",
    "obj",
    "out",
    "Debug",
    "Release",
    "x64",
    "logs",
    "Logs",
    "Library",
    "backups",
];

/// Newest change time of any file in `folder`, looking two levels down and at most
/// `budget` entries, so a huge folder never slows the app. The hand-off note itself
/// and backup zips are left out.
pub fn newest_change(folder: &Path, skip_file: Option<&Path>, budget: usize) -> Option<SystemTime> {
    let mut newest: Option<SystemTime> = None;
    let mut seen = 0usize;
    let mut stack = vec![(folder.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > budget {
                return newest;
            }
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if ft.is_dir() {
                if depth < 2 && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((e.path(), depth + 1));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let lower = name.to_lowercase();
            if lower.ends_with(".zip")
                || lower.ends_with(".tmp")
                || lower.ends_with(".log")
                || lower.starts_with("~$")
                || lower.starts_with("homebase-")
            {
                continue;
            }
            if skip_file.is_some_and(|s| s == e.path()) {
                continue;
            }
            if let Ok(m) = e.metadata().and_then(|m| m.modified())
                && newest.is_none_or(|n| m > n)
            {
                newest = Some(m);
            }
        }
    }
    newest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_template() {
        let t = "# HANDOFF: Website\n\nLast worked by: ChatGPT\nWhen: 2026-12-21 10:40\nDoing: labeled rip folders\nLast step finished: **wrote** the folder namer\nNext step: hook it into prust rip\nOpen questions:\n- Keep old folders?\n- (none)\nDon't: touch level files\nWorking now: nobody\nFiles touched: src/rip.rs\n\n## Notes\nNext: this is in notes and ignored? no, first wins\n";
        let h = parse_handoff(t);
        assert_eq!(h.last_worked_by, "ChatGPT");
        assert_eq!(h.when, "2026-12-21 10:40");
        assert_eq!(h.doing, "labeled rip folders");
        assert_eq!(h.last_step, "wrote the folder namer");
        assert_eq!(h.next_step, "hook it into prust rip");
        assert_eq!(h.open_questions, vec!["Keep old folders?"]);
        assert_eq!(h.dont, "touch level files");
        assert_eq!(h.working_now, "");
        assert_eq!(h.files_touched, "src/rip.rs");
        assert_eq!(
            parse_handoff("Working now: ChatGPT (since 10:40)").working_now,
            "ChatGPT (since 10:40)"
        );
    }

    #[test]
    fn review_findings_are_fixed() {
        let t = "# HANDOFF: X\nWorking now: Nobody.\nDon\u{2019}t: run the build\nOpen questions:\n1. keep old?\n2) rename?\nStatus checklist: D:\\x\\STATUS.md\n\n## Notes\nWhen: the user clicks X it crashes\nNext step: not this\n";
        let h = parse_handoff(t);
        assert_eq!(h.working_now, "");
        assert_eq!(h.dont, "run the build");
        assert_eq!(h.open_questions, vec!["keep old?", "rename?"]);
        assert_eq!(h.when, "");
        assert_eq!(h.next_step, "");
        assert_eq!(h.status_checklist, "D:\\x\\STATUS.md");
    }

    #[test]
    fn blanks_and_garbage() {
        assert!(parse_handoff("").is_empty());
        let h = parse_handoff("Next step: none\nOpen questions: (none)\nrandom text: x\n");
        assert!(h.is_empty());
        let h = parse_handoff("- **Next step:** do the thing\n");
        assert_eq!(h.next_step, "do the thing");
    }

    #[test]
    fn newest_change_skips_handoff_zip_and_build_dirs() {
        let d = std::env::temp_dir().join(format!("hb-handoff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("target")).unwrap();
        std::fs::create_dir_all(d.join("a/b/c/d")).unwrap();
        std::fs::write(d.join("HANDOFF.md"), "x").unwrap();
        assert_eq!(newest_change(&d, Some(&d.join("HANDOFF.md")), 1000), None);
        std::fs::write(d.join("target/x.o"), "x").unwrap();
        std::fs::write(d.join("backup.zip"), "x").unwrap();
        std::fs::write(d.join("a/b/c/d/deep.txt"), "x").unwrap();
        assert_eq!(newest_change(&d, Some(&d.join("HANDOFF.md")), 1000), None);
        std::fs::write(d.join("a/b/real.rs"), "x").unwrap();
        assert!(newest_change(&d, Some(&d.join("HANDOFF.md")), 1000).is_some());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn finds_handoff_in_order() {
        let d = std::env::temp_dir().join(format!("hb-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("notes")).unwrap();
        std::fs::create_dir_all(d.join("code")).unwrap();
        std::fs::write(d.join("code/HANDOFF.md"), "x").unwrap();
        std::fs::write(d.join("notes/HANDOFF.md"), "x").unwrap();
        let f = find_handoff(None, &[&d.join("notes"), &d.join("code")]).unwrap();
        assert!(f.starts_with(d.join("notes")));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
