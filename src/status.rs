//! Reads a project's status note (STATUS.md, START HERE, "where things stand") and pulls
//! out what's done, what's next and a short summary, so the list stays current
//! without anyone editing projects.toml.
//!
//! Read-only: status notes are never written.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Largest status note read. Bigger notes are read up to this size only.
const MAX_BYTES: u64 = 512 * 1024;
/// Longest single line shown.
const MAX_ITEM_CHARS: usize = 240;
/// Longest hand-off line kept.
const MAX_NOTE_CHARS: usize = 4000;
pub const MAX_NEXT: usize = 5;
pub const MAX_SUMMARY: usize = 4;

/// Usual names for a status note, checked in this order inside a project folder.
pub const STATUS_CANDIDATES: &[&str] = &[
    "00 Overview/STATUS.md",
    "STATUS.md",
    "00 STATUS.md",
    "00 CODE STATUS.md",
    "00 Overview/00 START HERE.md",
    "00 START HERE.md",
    "START HERE.md",
];

/// What the app learned from one status note.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatusInfo {
    /// Next steps, most important first.
    pub next: Vec<String>,
    /// A few lines on where the project stands.
    pub summary: Vec<String>,
    /// Checked-off items (`- [x]`, `✓`).
    pub done: usize,
    /// Open items (`- [ ]`, `○`, `✱`).
    pub open: usize,
}

/// Find the status note for a project: the one named in the list, or a usual name in
/// the folder.
pub fn find_status_file(explicit: Option<&Path>, folders: &[&Path]) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    for folder in folders {
        for name in STATUS_CANDIDATES {
            let p = folder.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    folders.iter().find_map(|f| other_status_note(f))
}

fn other_status_note(folder: &Path) -> Option<PathBuf> {
    // Any other note in the folder whose name says it's a status note.
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            p.is_file()
                && (n.ends_with(".md") || n.ends_with(".txt"))
                && (n.contains("status")
                    || n.contains("start here")
                    || (n.contains("where") && n.contains("stand")))
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Read a status note. Returns the text (up to the size cap) and its change time.
pub fn read_note(path: &Path) -> std::io::Result<(String, Option<SystemTime>)> {
    use std::io::Read;
    let f = std::fs::File::open(path)?;
    let modified = f.metadata().ok().and_then(|m| m.modified().ok());
    let mut buf = Vec::new();
    f.take(MAX_BYTES).read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned();
    Ok((text, modified))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NextRank {
    /// A line that starts with "Next:" or "Next step:".
    Explicit = 0,
    /// A list item under a heading like "Next" or "Fix next".
    NextHeading = 1,
    /// A plain sentence under such a heading (list items go first).
    NextParagraph = 2,
    /// An item marked in progress (✱).
    InProgress = 3,
    /// A list item under a heading like "Left to do" or "To do".
    TodoHeading = 4,
    /// A plain sentence under such a heading.
    TodoParagraph = 5,
    /// Any open checkbox (`- [ ]`, ○).
    OpenItem = 6,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Other,
    /// Finished work or history: old "Next:" lines here are not next steps.
    Done,
    Next,
    Todo,
    Summary,
}

fn classify_heading(h: &str, level: usize) -> Section {
    let h = h.to_lowercase();
    let words: Vec<&str> = h
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let word = |w: &str| words.contains(&w);
    if (word("done") && !h.contains("not done"))
        || word("history")
        || word("log")
        || word("finished")
        || word("completed")
        || word("changelog")
    {
        return Section::Done;
    }
    // A note's title ("# Pixel game: status") names the whole file, not a section.
    if level == 1
        && !(h.contains("where it stands")
            || h.contains("where things stand")
            || h.contains("next"))
    {
        return Section::Other;
    }
    let has = |w: &str| h.contains(w);
    if has("resume") || has("how to") {
        return Section::Other;
    }
    if has("next") {
        return Section::Next;
    }
    if has("left to do")
        || has("to do")
        || has("todo")
        || has("to-do")
        || has("remaining")
        || has("open items")
        || has("not done")
        || has("waiting")
    {
        return Section::Todo;
    }
    if has("where it stands")
        || has("where things stand")
        || has("stands now")
        || has("status")
        || has("current state")
        || has("right now")
        || has("summary")
    {
        return Section::Summary;
    }
    Section::Other
}

/// A list item: its indent, whether it is checked, whether it is in progress, its text.
struct Item {
    indent: usize,
    checked: Option<bool>,
    in_progress: bool,
    text: String,
}

fn parse_item(line: &str) -> Option<Item> {
    let indent = line.len() - line.trim_start().len();
    let t = line.trim();
    let mut rest;
    let mut in_progress = false;
    let mut checked = None;
    if let Some(r) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        rest = r.trim_start();
    } else if let Some(r) = t.strip_prefix('○') {
        rest = r.trim_start();
        checked = Some(false);
    } else if let Some(r) = t.strip_prefix('✱') {
        rest = r.trim_start();
        checked = Some(false);
        in_progress = true;
    } else if let Some(r) = strip_done_mark(t) {
        rest = r;
        checked = Some(true);
    } else if let Some(r) = strip_open_mark(t) {
        rest = r;
        checked = Some(false);
    } else {
        // "1." or "12)"
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 || digits > 3 {
            return None;
        }
        let r = &t[digits..];
        let r = r.strip_prefix(". ").or_else(|| r.strip_prefix(") "))?;
        rest = r.trim_start();
    }
    // Checkbox after the bullet.
    for (mark, val) in [("[ ]", false), ("[x]", true), ("[X]", true), ("[~]", false)] {
        if let Some(r) = rest.strip_prefix(mark) {
            rest = r.trim_start();
            checked = Some(val);
            if mark == "[~]" {
                in_progress = true;
            }
        }
    }
    // Status marks after the bullet ("- ✓ step").
    if checked.is_none() {
        if let Some(r) = strip_done_mark(rest) {
            rest = r;
            checked = Some(true);
        } else if let Some(r) = strip_open_mark(rest) {
            rest = r;
            checked = Some(false);
        } else if let Some(r) = rest.strip_prefix('○') {
            rest = r.trim_start();
            checked = Some(false);
        } else if let Some(r) = rest.strip_prefix('✱') {
            rest = r.trim_start();
            checked = Some(false);
            in_progress = true;
        }
    }
    let text = clean_inline(rest);
    if text.is_empty() {
        return None;
    }
    Some(Item {
        indent,
        checked,
        in_progress,
        text,
    })
}

const DONE_MARKS: &[char] = &['✓', '✔', '✅', '☑'];
const OPEN_MARKS: &[char] = &['☐', '⬜', '🔲'];

fn strip_mark<'a>(t: &'a str, marks: &[char]) -> Option<&'a str> {
    let first = t.chars().next()?;
    if !marks.contains(&first) {
        return None;
    }
    Some(
        t[first.len_utf8()..]
            .trim_start_matches('\u{fe0f}')
            .trim_start(),
    )
}
fn strip_done_mark(t: &str) -> Option<&str> {
    strip_mark(t, DONE_MARKS)
}
fn strip_open_mark(t: &str) -> Option<&str> {
    strip_mark(t, OPEN_MARKS)
}

/// Take Markdown marks out of a line so it reads as plain words.
pub fn clean_inline(s: &str) -> String {
    clean_to(s, MAX_ITEM_CHARS)
}

/// The same for hand-off and history lines, which other AIs read whole: a next step cut
/// off halfway is a wrong next step.
pub fn clean_long(s: &str) -> String {
    clean_to(s, MAX_NOTE_CHARS)
}

fn clean_to(s: &str, max: usize) -> String {
    // Long lines are cut first so a strange file can never make this slow.
    let chars: Vec<char> = s.chars().take(max * 8).collect();
    let mut out = String::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '*' | '`' => {}
            '_' if i + 1 < chars.len() && chars[i + 1] == '_' => {
                i += 1;
            }
            '[' => {
                // [text](url) -> text
                if let Some(close) = chars[i..].iter().take(300).position(|&c| c == ']') {
                    let close = i + close;
                    if close + 1 < chars.len()
                        && chars[close + 1] == '('
                        && let Some(end) = chars[close..].iter().take(600).position(|&c| c == ')')
                    {
                        let text: String = chars[i + 1..close].iter().collect();
                        out.push_str(&text);
                        i = close + end + 1;
                        continue;
                    }
                }
                out.push(c);
            }
            '<' => {
                // Drop simple HTML tags like <br>.
                if let Some(end) = chars[i..].iter().take(14).position(|&c| c == '>')
                    && end <= 12
                    && chars[i + 1..i + end]
                        .iter()
                        .all(|c| c.is_ascii_alphabetic() || *c == '/')
                {
                    i += end + 1;
                    out.push(' ');
                    continue;
                }
                out.push(c);
            }
            _ => out.push(c),
        }
        i += 1;
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&collapsed, max)
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut t: String = s.chars().take(max - 1).collect();
    t = t.trim_end().to_owned();
    t.push('…');
    t
}

/// The text of a Markdown heading (`## Next`), or None. `#1 priority` is not a heading.
fn heading(t: &str) -> Option<&str> {
    let hashes = t.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &t[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    Some(rest.trim())
}

fn explicit_next(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    for p in ["next step:", "next steps:", "next up:", "next:", "do next:"] {
        if lower.starts_with(p) {
            let rest = text[p.len()..].trim();
            if !rest.is_empty() {
                return Some(rest.to_owned());
            }
        }
    }
    None
}

/// Put list items that were wrapped over several lines back on one line. A line belongs to the item above it when it
/// is indented deeper than that item and isn't an item, heading, table, quote or code fence itself.
/// A plain line joins the plain line above it only when that one is long (80 characters or more), so short notes
/// written one per line stay separate.
fn join_wrapped(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut item_indent: Option<usize> = None;
    let mut after_long_plain = false;
    let mut in_code = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        let t = line.trim();
        let fence = t.starts_with("```") || t.starts_with("~~~");
        if fence {
            in_code = !in_code;
        }
        if fence || in_code || t.is_empty() {
            item_indent = None;
            after_long_plain = false;
        } else if let Some(item) = parse_item(line) {
            item_indent = Some(item.indent);
            after_long_plain = false;
        } else {
            let indent = line.len() - line.trim_start().len();
            let own_line = heading(t).is_some()
                || t.starts_with('|')
                || t.starts_with('>')
                || t.starts_with("---")
                || (t.starts_with("**") && t.ends_with("**"))
                || explicit_next(&clean_inline(t)).is_some();
            let long = t.chars().count() >= 80;
            let belongs = item_indent.is_some_and(|base| indent > base) || after_long_plain;
            if belongs
                && !own_line
                && let Some(last) = out.last_mut()
            {
                last.push(' ');
                last.push_str(t);
                after_long_plain = after_long_plain && long;
                continue;
            }
            item_indent = None;
            after_long_plain = long && !own_line;
        }
        out.push(line.to_owned());
    }
    out
}

/// Pull next steps, a summary and checkbox counts out of a status note.
pub fn parse_status(text: &str) -> StatusInfo {
    let mut info = StatusInfo::default();
    let mut next: Vec<(NextRank, usize, String)> = Vec::new();
    let mut summary: Vec<String> = Vec::new();
    let mut first_paragraph: Option<String> = None;
    let mut section = Section::Other;
    // Indent of the first item in the current section; deeper items are sub-points.
    let mut section_indent: Option<usize> = None;
    let mut in_code = false;
    let mut order = 0usize;
    let mut saw_heading = false;

    for line in &join_wrapped(text) {
        let line = line.as_str();
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(h) = heading(t) {
            let level = t.chars().take_while(|&c| c == '#').count();
            section = classify_heading(h, level);
            section_indent = None;
            saw_heading = true;
            // "## Next: build the window" carries the step in the heading.
            if section != Section::Done
                && let Some(n) = explicit_next(&clean_inline(h))
            {
                next.push((NextRank::Explicit, order, n));
                order += 1;
            }
            continue;
        }
        // Bold pseudo-headings like "**Next steps**" on their own line.
        if t.starts_with("**")
            && t.ends_with("**")
            && t.len() > 4
            && !t[2..t.len() - 2].contains("**")
        {
            let h = clean_inline(t);
            if explicit_next(&h).is_none() {
                let s = classify_heading(&h, 3);
                if s != Section::Other {
                    section = s;
                    section_indent = None;
                }
                continue;
            }
        }
        if t.is_empty() || t.starts_with('|') || t.starts_with("---") || t.starts_with('>') {
            continue;
        }

        if let Some(item) = parse_item(line) {
            match item.checked {
                Some(true) => info.done += 1,
                Some(false) => info.open += 1,
                None => {}
            }
            if item.checked == Some(true) || section == Section::Done {
                continue;
            }
            if let Some(n) = explicit_next(&item.text) {
                next.push((NextRank::Explicit, order, n));
                order += 1;
                continue;
            }
            let top_level = match section_indent {
                None => {
                    section_indent = Some(item.indent);
                    true
                }
                Some(base) => item.indent <= base,
            };
            if item.checked == Some(true) {
                continue;
            }
            let rank = match section {
                Section::Next if top_level => Some(NextRank::NextHeading),
                Section::Todo if top_level => Some(NextRank::TodoHeading),
                _ if item.in_progress => Some(NextRank::InProgress),
                _ if item.checked == Some(false) => Some(NextRank::OpenItem),
                _ => None,
            };
            if let Some(r) = rank {
                next.push((r, order, item.text.clone()));
                order += 1;
            } else if section == Section::Summary && top_level && summary.len() < MAX_SUMMARY {
                summary.push(item.text);
            }
            continue;
        }

        // A plain paragraph line.
        let plain = clean_inline(t);
        if plain.is_empty() {
            continue;
        }
        if section == Section::Done {
            continue;
        }
        if let Some(n) = explicit_next(&plain) {
            next.push((NextRank::Explicit, order, n));
            order += 1;
            continue;
        }
        if section == Section::Next {
            next.push((NextRank::NextParagraph, order, plain));
            order += 1;
        } else if section == Section::Todo {
            next.push((NextRank::TodoParagraph, order, plain));
            order += 1;
        } else if section == Section::Summary && summary.len() < MAX_SUMMARY {
            summary.push(plain);
        } else if first_paragraph.is_none() && saw_heading {
            first_paragraph = Some(plain);
        }
    }

    next.sort_by_key(|a| (a.0, a.1));
    let mut seen = std::collections::HashSet::new();
    info.next = next
        .into_iter()
        .map(|(_, _, t)| t)
        .filter(|t| seen.insert(t.to_lowercase()))
        .take(MAX_NEXT)
        .collect();
    if summary.is_empty()
        && let Some(p) = first_paragraph
    {
        summary.push(p);
    }
    info.summary = summary;
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_heading_wins_over_open_boxes() {
        let t = "# Status\n\n- [x] built it\n- [ ] something open\n\n## Next\n1. Do the thing\n   - sub point\n2. Then the other\n";
        let s = parse_status(t);
        assert_eq!(s.next[0], "Do the thing");
        assert_eq!(s.next[1], "Then the other");
        assert_eq!(s.next[2], "something open");
        assert!(!s.next.iter().any(|n| n == "sub point"));
        assert_eq!(s.done, 1);
        assert_eq!(s.open, 1);
    }

    #[test]
    fn review_findings_are_fixed() {
        // Checked "Next:" items and old Next lines under Done are not next steps.
        let t = "## Done\nNext: old thing\n- [x] Next: build window\n## Next\n- real one\n";
        assert_eq!(parse_status(t).next, vec!["real one"]);
        // A plain sentence under a Next heading counts.
        assert_eq!(
            parse_status("## Next step\nHook it into prust rip.\n").next,
            vec!["Hook it into prust rip."]
        );
        // ...but list items under the heading come before an intro sentence.
        let t = "## Fix next\nFinding names point to reports.\n1. Remove xfinity\n";
        assert_eq!(
            parse_status(t).next,
            vec!["Remove xfinity", "Finding names point to reports."]
        );
        // "#1 priority" is not a heading.
        let t = "## Next\n#1 priority is speed\n- do it\n";
        assert!(parse_status(t).next.contains(&"do it".to_owned()));
        // Emoji check marks.
        let t = "## Next\n- ✅ step one\n- ⬜ step two\n✔\u{fe0f} three\n";
        let s = parse_status(t);
        assert_eq!(s.next, vec!["step two"]);
        assert_eq!((s.done, s.open), (2, 1));
        // "Abandoned ideas" is not a done section.
        assert_eq!(classify_heading("Abandoned ideas", 2), Section::Other);
        // Huge lines stay fast.
        let line = "[".repeat(200_000);
        let t0 = std::time::Instant::now();
        let _ = clean_inline(&line);
        let line = "<".repeat(200_000);
        let _ = clean_inline(&line);
        assert!(t0.elapsed().as_secs_f32() < 1.0);
    }

    #[test]
    fn wrapped_items_are_one_step() {
        let s = parse_status(
            "## Next\n\n1. Add the label column to\n   the rip window\n2. Then rerun\n   the tests\n",
        );
        assert_eq!(
            s.next,
            [
                "Add the label column to the rip window",
                "Then rerun the tests"
            ]
        );
        let long = "Built in the work copy with its own git, so the original folder is not edited at all. The";
        let s = parse_status(&format!("## Next\n\n{long}\nrelease folder is new.\n"));
        assert_eq!(s.next, [format!("{long} release folder is new.")]);
        let s = parse_status("## Next\n\nShort one\nShort two\n");
        assert_eq!(s.next, ["Short one", "Short two"]);
    }

    #[test]
    fn explicit_next_line_comes_first() {
        let t = "# A\n## Next\n- later thing\n\n**Next step:** call the plumber\n";
        let s = parse_status(t);
        assert_eq!(s.next[0], "call the plumber");
    }

    #[test]
    fn claude_checklist_marks() {
        let t = "Header\n\n✓ Plan it\n✱ Build it\n○ Test it\n";
        let s = parse_status(t);
        assert_eq!(s.next, vec!["Build it", "Test it"]);
        assert_eq!(s.done, 1);
        assert_eq!(s.open, 2);
    }

    #[test]
    fn summary_from_where_it_stands() {
        let t = "# STATUS\n\nIntro line about the file.\n\n## Where it stands now\n\n1. Final build: **1.4.2**.\n2. Programs work.\n   - nested\n\n## Left to do\n- Fix Beta's two findings\n";
        let s = parse_status(t);
        assert_eq!(s.summary, vec!["Final build: 1.4.2.", "Programs work."]);
        assert_eq!(s.next, vec!["Fix Beta's two findings"]);
    }

    #[test]
    fn fix_next_heading_and_bold_groups() {
        let t = "## Fix next (easiest first)\n\n**Quick, high value**\n1. Remove xfinity\n2. Clear lists\n";
        let s = parse_status(t);
        assert_eq!(s.next, vec!["Remove xfinity", "Clear lists"]);
    }

    #[test]
    fn how_to_resume_is_not_next() {
        let t = "## How to resume\n1. Read START HERE\n## Next\n- Real step\n";
        let s = parse_status(t);
        assert_eq!(s.next, vec!["Real step"]);
    }

    #[test]
    fn code_blocks_and_tables_are_skipped() {
        let t = "## Next\n```\n- not a step\n```\n| a | b |\n- real\n";
        assert_eq!(parse_status(t).next, vec!["real"]);
    }

    #[test]
    fn links_and_marks_are_cleaned() {
        assert_eq!(
            clean_inline("See **[the plan](http://x/y)** and `prust.exe`<br>now"),
            "See the plan and prust.exe now"
        );
    }

    #[test]
    fn long_lines_are_cut() {
        let long = "x".repeat(500);
        let s = parse_status(&format!("## Next\n- {long}\n"));
        assert!(s.next[0].chars().count() <= MAX_ITEM_CHARS);
        assert!(s.next[0].ends_with('…'));
    }

    #[test]
    fn paragraph_fallback_summary() {
        let t = "# Beta app\n\nThe front door for Beta. Opens Studio.\n\n## Notes\n- a note\n";
        let s = parse_status(t);
        assert_eq!(s.summary, vec!["The front door for Beta. Opens Studio."]);
        assert!(s.next.is_empty());
    }

    #[test]
    fn empty_and_garbage_input() {
        assert_eq!(parse_status(""), StatusInfo::default());
        let junk: String = (0..2000)
            .map(|i| char::from_u32(i % 0x2FF + 1).unwrap_or('x'))
            .collect();
        let _ = parse_status(&junk);
    }

    #[test]
    fn finds_status_file_in_folder() {
        let dir = std::env::temp_dir().join(format!("hb-status-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("00 Overview")).unwrap();
        std::fs::write(dir.join("00 Overview/STATUS.md"), "# s").unwrap();
        std::fs::write(dir.join("README.md"), "# r").unwrap();
        let f = find_status_file(None, &[&dir]).unwrap();
        assert!(f.ends_with("00 Overview/STATUS.md"));
        std::fs::remove_file(dir.join("00 Overview/STATUS.md")).unwrap();
        std::fs::write(dir.join("00 MY APP STATUS.md"), "# s").unwrap();
        let f = find_status_file(None, &[&dir]).unwrap();
        assert!(f.ends_with("00 MY APP STATUS.md"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_a_real_status() {
        // The real STATUS.md from Pixel game, when this runs where it exists.
        let p = Path::new("/no-such-folder/Pixel game/00 Overview/STATUS.md");
        if let Ok((text, _)) = read_note(p) {
            let s = parse_status(&text);
            assert!(!s.next.is_empty(), "no next steps found");
            assert!(!s.summary.is_empty(), "no summary found");
        }
    }
}
