//! News from other tools (any program) dropped into the
//! inbox folder as small `.json` or `.txt` files. Read-only: Home Base never changes or
//! deletes them; the tool that wrote a file owns it.
//!
//! JSON format (one object, or a list of them):
//! ```json
//! { "from": "Disk Scan", "project": "Disk Scan", "message": "Scan done: 12 GB of duplicates.",
//!   "next": "Look over the duplicates list", "time": "2026-12-21 10:30", "level": "info" }
//! ```
//! Only `message` is required. `level` can be "info" or "warning".

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_FILES: usize = 200;
pub const MAX_ITEMS: usize = 100;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FeedItem {
    #[serde(default)]
    pub from: String,
    /// Project name as written in projects.toml (not case sensitive). Empty: general news.
    #[serde(default)]
    pub project: String,
    pub message: String,
    #[serde(default)]
    pub next: String,
    /// Time as the sending tool wrote it. Shown as is.
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub level: String,
    /// File it came from (filled in by Home Base).
    #[serde(skip)]
    pub file: PathBuf,
    /// When the file last changed (filled in by Home Base).
    #[serde(skip)]
    pub modified: Option<SystemTime>,
}

impl FeedItem {
    pub fn is_warning(&self) -> bool {
        self.level.eq_ignore_ascii_case("warning") || self.level.eq_ignore_ascii_case("warn")
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(FeedItem),
    Many(Vec<FeedItem>),
}

/// Read every news file in the inbox, newest first. Bad files are skipped and named in
/// `problems`.
pub fn read_inbox(dir: &Path) -> (Vec<FeedItem>, Vec<String>) {
    let mut items = Vec::new();
    let mut problems = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (items, problems);
    };
    let mut files: Vec<(PathBuf, Option<SystemTime>)> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let meta = e.metadata().ok()?;
            (meta.is_file() && (ext == "json" || ext == "txt") && meta.len() <= MAX_FILE_BYTES)
                .then(|| (p, meta.modified().ok()))
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    files.truncate(MAX_FILES);

    for (path, modified) in files {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let is_json = path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("json"));
        let mut file_items = if is_json {
            match serde_json::from_str::<OneOrMany>(text) {
                Ok(OneOrMany::One(i)) => vec![i],
                Ok(OneOrMany::Many(v)) => v,
                Err(e) => {
                    problems.push(format!(
                        "{} could not be read: {e}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    continue;
                }
            }
        } else {
            let lines: Vec<&str> = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            if lines.is_empty() {
                continue;
            }
            vec![FeedItem {
                from: name.clone(),
                project: String::new(),
                message: lines.iter().take(6).copied().collect::<Vec<_>>().join(" "),
                next: String::new(),
                time: String::new(),
                level: String::new(),
                file: PathBuf::new(),
                modified: None,
            }]
        };
        for it in &mut file_items {
            it.message = crate::status::clean_inline(&it.message);
            it.next = crate::status::clean_inline(&it.next);
            it.from = crate::status::clean_inline(&it.from);
            it.time = crate::status::clean_inline(&it.time);
            it.project = crate::status::clean_inline(&it.project);
            if it.from.trim().is_empty() {
                it.from = name.clone();
            }
            it.file = path.clone();
            it.modified = modified;
        }
        items.extend(file_items.into_iter().filter(|i| !i.message.is_empty()));
        if items.len() >= MAX_ITEMS {
            items.truncate(MAX_ITEMS);
            break;
        }
    }
    (items, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_list_and_text() {
        let dir = std::env::temp_dir().join(format!("hb-inbox-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("scan.json"),
            r#"{"from":"Disk Scan","project":"Disk Scan","message":"Scan done","next":"Check dupes"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("other.json"),
            r#"[{"message":"a","project":"Beta","level":"warning"},{"message":"b"}]"#,
        )
        .unwrap();
        std::fs::write(dir.join("note.txt"), "\u{feff}Hello\nworld\n").unwrap();
        std::fs::write(dir.join("broken.json"), "{nope").unwrap();
        std::fs::write(dir.join("ignored.exe"), "x").unwrap();
        let (items, problems) = read_inbox(&dir);
        assert_eq!(items.len(), 4, "{items:?}");
        assert_eq!(problems.len(), 1);
        assert!(items.iter().any(|i| i.from == "other" && i.message == "b"));
        assert!(
            items
                .iter()
                .any(|i| i.from == "note" && i.message == "Hello world")
        );
        assert!(items.iter().any(|i| i.is_warning()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_inbox_is_fine() {
        let (i, p) = read_inbox(Path::new("/definitely/not/here"));
        assert!(i.is_empty() && p.is_empty());
    }
}
