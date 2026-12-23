//! What happened lately: every project's HANDOFF-HISTORY.md read as one list, and which
//! AI a name belongs to. Read-only.

use chrono::{NaiveDate, NaiveDateTime};

/// One line of a history note: `- 2026-12-21 10:40 · ChatGPT · built it; next: hook it up`.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub project: String,
    pub when: String,
    pub time: Option<NaiveDateTime>,
    pub who: String,
    pub did: String,
    pub next: String,
}

/// Lines kept per project.
pub const PER_PROJECT: usize = 60;

/// The AIs that share the hub, by family. A name like "Code (Opus 5.6)" is Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Claude,
    ChatGpt,
    You,
    Other,
}

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Family::Claude => "Claude",
            Family::ChatGpt => "ChatGPT",
            Family::You => "You",
            Family::Other => "Other",
        }
    }
}

pub fn family(who: &str) -> Family {
    let l = who.to_lowercase();
    let words: Vec<&str> = l
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |w: &str| words.contains(&w);
    if has("codex") || has("gpt") || has("chatgpt") {
        Family::ChatGpt
    } else if has("claude") || words.first() == Some(&"code") || has("opus") {
        Family::Claude
    } else if has("you") {
        Family::You
    } else {
        Family::Other
    }
}

/// "2026-12-22 11:26 (Eastern)" or "2026-12-22" as a time on this PC's clock.
pub fn parse_when(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    if let Some(t) = s.get(..16)
        && let Ok(t) = NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M")
    {
        return Some(t);
    }
    NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(0, 0, 0)
}

pub fn parse_history(project: &str, text: &str) -> Vec<Entry> {
    let clean = crate::status::clean_long;
    text.lines()
        .filter_map(|l| {
            let l = l.trim().strip_prefix("- ")?;
            let mut parts = l.splitn(3, " · ");
            let when = parts.next()?.trim().to_owned();
            let time = parse_when(&when)?;
            let who = clean(parts.next()?);
            let rest = parts.next()?;
            let (did, next) = rest.split_once("; next: ").unwrap_or((rest, ""));
            Some(Entry {
                project: project.to_owned(),
                when,
                time: Some(time),
                who,
                did: clean(did),
                next: clean(next),
            })
        })
        .take(PER_PROJECT)
        .collect()
}

/// Seconds between a note's time and now (0 when it is in the future).
pub fn secs_since(t: NaiveDateTime) -> u64 {
    (chrono::Local::now().naive_local() - t)
        .num_seconds()
        .max(0) as u64
}

/// "2 hours ago".
pub fn rough_age(secs: u64) -> String {
    match secs {
        0..=89 => "just now".to_owned(),
        90..=3_599 => format!("{} minutes ago", secs / 60),
        3_600..=7_199 => "1 hour ago".to_owned(),
        7_200..=86_399 => format!("{} hours ago", secs / 3_600),
        86_400..=172_799 => "yesterday".to_owned(),
        _ => format!("{} days ago", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_lines_are_read_and_odd_lines_skipped() {
        let t = "# HANDOFF history: P\n\nNewest first.\n\n- 2026-12-22 11:26 · ChatGPT · Fixed `x`; next: test it\n- 2026-12-21 · Claude (chat) · first draft\n- a loose bullet\n- 2026-13-99 · Bad · date\n";
        let e = parse_history("P", t);
        assert_eq!(e.len(), 2);
        assert_eq!(
            (e[0].who.as_str(), e[0].did.as_str()),
            ("ChatGPT", "Fixed x")
        );
        assert_eq!(e[0].next, "test it");
        assert_eq!(e[1].next, "");
        assert!(e[0].time > e[1].time);
    }

    #[test]
    fn names_go_to_the_right_ai() {
        for (n, f) in [
            ("Code (Opus 5.6)", Family::Claude),
            ("Claude chat (web)", Family::Claude),
            ("Claude Code", Family::Claude),
            ("ChatGPT", Family::ChatGpt),
            ("ChatGPT (Codex)", Family::ChatGpt),
            ("You (Home Base)", Family::You),
            ("Somebody", Family::Other),
        ] {
            assert_eq!(family(n), f, "{n}");
        }
    }

    #[test]
    fn times_with_and_without_a_clock() {
        assert!(parse_when("2026-12-22 11:26 (Eastern)").is_some());
        assert!(parse_when("2026-12-22").is_some());
        assert!(parse_when("soon").is_none());
        assert!(parse_when("é").is_none());
        assert_eq!(rough_age(7200), "2 hours ago");
    }
}
