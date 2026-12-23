//! Looks for private things in text before it is shared: mail addresses, keys, passwords,
//! phone and card numbers, folder paths with a user name, and words the user typed.
//! Everything happens on this PC.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The file and line, or just the line for pasted text.
    pub place: String,
    pub what: &'static str,
    /// A piece of it. Keys and passwords are cut short.
    pub bit: String,
}

/// What a whole folder gave.
#[derive(Debug, Default, Clone)]
pub struct Report {
    pub found: Vec<Found>,
    pub files: usize,
    /// Not read: too big, not text, or it couldn't be opened.
    pub skipped: usize,
    /// There was more than the limits below, so not everything was looked at.
    pub cut: bool,
}

const MAX_FILES: usize = 5000;
const MAX_FOUND: usize = 300;
const MAX_SIZE: u64 = 2 << 20;
const MAX_LINE: usize = 20_000;

const KEYS: &[&str] = &[
    "sk-",
    "ghp_",
    "gho_",
    "github_pat_",
    "AKIA",
    "AIza",
    "xoxb-",
    "xoxp-",
    "hf_",
    "glpat-",
];
const SECRETS: &[&str] = &[
    "password", "passwort", "passcode", "api key", "api_key", "apikey", "secret", "token",
];

fn short(c: &[char], keep: usize) -> String {
    let mut s: String = c.iter().take(keep).collect();
    if c.len() > keep {
        s.push('…');
    }
    s
}

/// Where `what` (lower case) starts in `line` (lower case), from `from` on.
fn find(line: &[char], what: &str, from: usize) -> Option<usize> {
    let w: Vec<char> = what.chars().collect();
    if w.is_empty() || line.len() < w.len() {
        return None;
    }
    (from..=line.len() - w.len()).find(|&i| line[i..i + w.len()] == w[..])
}

fn luhn(d: &[u32]) -> bool {
    let sum: u32 = d
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &n)| match (i % 2, n * 2) {
            (0, _) => n,
            (_, t) if t > 9 => t - 9,
            (_, t) => t,
        })
        .sum();
    sum.is_multiple_of(10) && d.iter().any(|&n| n != 0)
}

fn numbers(c: &[char], hit: &mut dyn FnMut(&'static str, String)) {
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() || (i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '.')) {
            i += 1;
            continue;
        }
        let from = i;
        while i < c.len()
            && (c[i].is_ascii_digit()
                || ("-. ()".contains(c[i]) && c[i + 1..].iter().take(2).any(char::is_ascii_digit)))
        {
            i += 1;
        }
        let run: String = c[from..i].iter().collect();
        if c.get(i).is_some_and(|x| x.is_alphanumeric()) {
            continue;
        }
        let groups: Vec<&str> = run
            .split(|x: char| !x.is_ascii_digit())
            .filter(|g| !g.is_empty())
            .collect();
        let sizes: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        let digits: Vec<u32> = run.chars().filter_map(|x| x.to_digit(10)).collect();
        if sizes == [3, 2, 4] && run.contains('-') {
            hit("ID number", "•••-••-••••".into());
        } else if matches!(sizes[..], [3, 3, 4] | [1, 3, 3, 4]) {
            hit("phone number", run);
        } else if (sizes == [4, 4, 4, 4] || sizes == [4, 6, 5] || sizes == [16]) && luhn(&digits) {
            hit("card number", format!("{}…", &run[..4]));
        } else if sizes.len() == 4 && run.matches('.').count() == 3 {
            let p: Vec<u32> = groups.iter().filter_map(|g| g.parse().ok()).collect();
            let home = matches!(
                p[..],
                [10 | 127 | 0 | 1, ..] | [192, 168, ..] | [172, 16..=31, ..]
            );
            if p.len() == 4 && p.iter().all(|&n| n <= 255) && !home {
                hit("internet address", run);
            }
        }
    }
}

/// Everything in this text that looks private. `file` goes in front of the line number.
pub fn check_text(text: &str, file: &str, words: &[String]) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let c: Vec<char> = line.chars().take(MAX_LINE).collect();
        let low: Vec<char> = c.iter().map(char::to_ascii_lowercase).collect();
        let place = if file.is_empty() {
            format!("line {}", n + 1)
        } else {
            format!("{file}, line {}", n + 1)
        };
        let mut hit = |what: &'static str, bit: String| {
            let f = Found {
                place: place.clone(),
                what,
                bit,
            };
            if !out.contains(&f) {
                out.push(f);
            }
        };
        for at in (0..c.len()).filter(|&i| c[i] == '@') {
            let ok = |x: &char| x.is_ascii_alphanumeric() || "._%+-".contains(*x);
            let a = at - c[..at].iter().rev().take_while(|x| ok(x)).count();
            let b = at + 1 + c[at + 1..].iter().take_while(|x| ok(x)).count();
            let host: String = c[at + 1..b].iter().collect();
            let host = host.trim_end_matches('.');
            let end_ok = host.rsplit_once('.').is_some_and(|(h, t)| {
                !h.is_empty() && t.len() >= 2 && t.chars().all(|x| x.is_ascii_alphabetic())
            });
            if a < at && end_ok && !host.ends_with("noreply.github.com") {
                hit("mail address", format!("{}@{host}", short(&c[a..at], 3)));
            }
        }
        for start in [":\\users\\", ":/users/", ":\\\\users\\\\", "/home/"] {
            let mut from = 0;
            while let Some(i) = find(&low, start, from) {
                from = i + start.len();
                let name: String = c[from..]
                    .iter()
                    .take_while(|x| !"\\/\"'<>|*?:;,`)".contains(**x))
                    .collect();
                let plain = name.trim().to_lowercase();
                if !matches!(
                    plain.as_str(),
                    "" | "public" | "default" | "you" | "name" | "yourname"
                ) && !plain.starts_with(['%', '[', '{', '$'])
                {
                    hit(
                        "folder with a user name",
                        name.trim().chars().take(40).collect(),
                    );
                }
            }
        }
        for k in KEYS {
            let k: Vec<char> = k.chars().collect();
            for i in 0..c.len().saturating_sub(k.len() - 1) {
                if c[i..i + k.len()] == k[..] && (i == 0 || !c[i - 1].is_ascii_alphanumeric()) {
                    let len = c[i..]
                        .iter()
                        .take_while(|x| x.is_ascii_alphanumeric() || "-_".contains(**x))
                        .count();
                    if len >= k.len() + 14 {
                        hit("key", short(&c[i..i + len], k.len() + 3));
                    }
                }
            }
        }
        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
            hit("key", "a private key file".into());
        }
        for s in SECRETS {
            let mut from = 0;
            while let Some(i) = find(&low, s, from) {
                from = i + s.chars().count();
                let rest: Vec<char> = c[from..]
                    .iter()
                    .copied()
                    .skip_while(|x| x.is_whitespace() || "\"'".contains(*x))
                    .collect();
                if !matches!(rest.first(), Some(':' | '=')) {
                    continue;
                }
                let value: Vec<char> = rest[1..]
                    .iter()
                    .copied()
                    .skip_while(|x| x.is_whitespace() || "\"'".contains(*x))
                    .take_while(|x| !x.is_whitespace() && !"\"'".contains(*x))
                    .collect();
                if value.len() >= 4 && !"[<{$%(".contains(value[0]) {
                    hit("password or key", format!("{s}: {}", short(&value, 2)));
                }
            }
        }
        numbers(&c, &mut hit);
        for w in words {
            let lw: Vec<char> = w.chars().map(|x| x.to_ascii_lowercase()).collect();
            let mut from = 0;
            while let Some(i) = find(&low, &lw.iter().collect::<String>(), from) {
                from = i + lw.len();
                let edge = |x: Option<&char>| x.is_none_or(|x| !x.is_alphanumeric());
                if edge(i.checked_sub(1).and_then(|b| low.get(b))) && edge(low.get(from)) {
                    hit("your word", w.clone());
                }
            }
        }
        if out.len() >= MAX_FOUND {
            break;
        }
    }
    out
}

/// Look through every text file in a folder, and at the file names.
pub fn check_folder(dir: &Path, words: &[String]) -> Report {
    let mut r = Report::default();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(list) = std::fs::read_dir(&d) else {
            r.skipped += 1;
            continue;
        };
        for e in list.flatten() {
            let (Ok(kind), path) = (e.file_type(), e.path()) else {
                continue;
            };
            let name = e.file_name().to_string_lossy().into_owned();
            if kind.is_symlink() {
                continue;
            }
            let shown = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .display()
                .to_string();
            r.found
                .extend(check_text(&name, "", words).into_iter().map(|f| Found {
                    place: format!("the name of {shown}"),
                    ..f
                }));
            if kind.is_dir() {
                if !matches!(name.as_str(), ".git" | "target" | "node_modules") {
                    todo.push(path);
                }
                continue;
            }
            if r.files + r.skipped >= MAX_FILES || r.found.len() >= MAX_FOUND {
                r.cut = true;
                return r;
            }
            let small = e.metadata().is_ok_and(|m| m.len() <= MAX_SIZE);
            match small.then(|| std::fs::read(&path)) {
                Some(Ok(b)) if !b.contains(&0) => {
                    r.files += 1;
                    r.found
                        .extend(check_text(&String::from_utf8_lossy(&b), &shown, words));
                }
                _ => r.skipped += 1,
            }
        }
    }
    r
}

/// "a, b" as a list of words to look for. Very short ones would match everything.
pub fn words(typed: &str) -> Vec<String> {
    typed
        .split(',')
        .map(|w| w.trim().to_owned())
        .filter(|w| w.chars().count() >= 3)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(t: &str) -> Vec<&'static str> {
        check_text(t, "", &["Sam Example".into()])
            .iter()
            .map(|f| f.what)
            .collect()
    }

    #[test]
    fn private_things_are_found() {
        let key = format!("ghp_{}", "a1B2".repeat(6));
        for (t, what) in [
            ("write to someone@example.com today", "mail address"),
            (
                "saved in C:\\Users\\Sam Example\\Desktop",
                "folder with a user name",
            ),
            ("password: hunter22", "password or key"),
            ("\"api_key\": \"abcd1234\"", "password or key"),
            ("call (212) 555-0143", "phone number"),
            ("card 4111 1111 1111 1111", "card number"),
            ("id 123-45-6789", "ID number"),
            ("server 203.0.113.9 is up", "internet address"),
            ("thanks, sam example!", "your word"),
            (key.as_str(), "key"),
        ] {
            assert!(kinds(t).contains(&what), "{t}: {:?}", kinds(t));
        }
        // The key itself is never shown whole.
        assert!(
            check_text(&key, "", &[])
                .iter()
                .all(|f| !f.bit.contains(&key))
        );
    }

    #[test]
    fn everyday_text_stays_quiet() {
        for t in [
            "Done on 2026-12-22 17:13, version 1.9.8, 3 of 12 pages.",
            "Never put a password in a note. API key: [ask me]",
            "C:\\Users\\Public\\Music and http://127.0.0.1:3001 and 192.168.1.20",
            "The @media rule and an e-mail @ noon",
            "Size 1920 x 1080, 2400x1350, code 1234-5678",
        ] {
            assert_eq!(kinds(t), Vec::<&str>::new(), "{t}");
        }
    }

    #[test]
    fn a_folder_is_read_and_left_alone() {
        let d = std::env::temp_dir().join(format!("home-base-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a/.git")).unwrap();
        std::fs::write(d.join("a/n.md"), "one\npassword = hunter22\n").unwrap();
        std::fs::write(d.join("a/.git/x"), "password = hunter22").unwrap();
        std::fs::write(d.join("b.bin"), [0u8, 1, 2]).unwrap();
        let r = check_folder(&d, &[]);
        assert_eq!((r.files, r.skipped, r.found.len()), (1, 1, 1));
        assert!(r.found[0].place.ends_with("n.md, line 2"), "{:?}", r.found);
        assert_eq!(words("Al, Sam Example ,"), ["Sam Example"]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
