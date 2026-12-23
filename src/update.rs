//! Keeping a project's hand-off note, its history and its `projects.toml` lines up to
//! date in one step. Used by the `homebase` command, never by the window.
//!
//! Only the lines that change are touched; everything else in a file stays as written.
//! The old version is kept in `backups\homebase` before every change.

use crate::config::{ProjectList, State};
use crate::{fsutil, handoff, model};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub type Res<T> = Result<T, String>;

/// Keys of the hand-off note, in the template's order.
const KEYS: &[&str] = &[
    "Last worked by",
    "When",
    "Working now",
    "Step now",
    "Checked in",
    "Doing",
    "Last step finished",
    "Next step",
    "Open questions",
    "Don't",
    "Files touched",
    "Status checklist",
];

/// What `finish` was told.
#[derive(Debug, Default, Clone)]
pub struct Finish {
    pub who: String,
    pub did: String,
    pub next: String,
    pub doing: Option<String>,
    /// None leaves the questions as they are; an empty list writes "none".
    pub questions: Option<Vec<String>>,
    pub dont: Option<String>,
    pub files: Option<String>,
    pub state: Option<State>,
    pub waiting_on: Option<String>,
    pub force: bool,
}

/// A project typed into the "Add a project" box.
#[derive(Debug, Default, Clone)]
pub struct NewProject {
    pub name: String,
    pub what: String,
    pub folder: String,
    pub next: String,
    /// Which notes and folders it starts with.
    pub kind: crate::learn::Kind,
}

/// Add a project to the list, with its own notes folder and first hand-off note.
pub fn add_project(base: &Path, n: &NewProject) -> Res<String> {
    let name = need(&n.name, "A name")?;
    let folder = n.folder.trim().trim_matches('"').trim().to_owned();
    // With a layout, one new folder can be made. The folder it goes in has to be there.
    let new_folder = n.kind != crate::learn::Kind::Plain
        && Path::new(&folder).is_absolute()
        && !Path::new(&folder).exists()
        && Path::new(&folder).parent().is_some_and(Path::is_dir);
    if !folder.is_empty() && !new_folder && !Path::new(&folder).is_dir() {
        return Err(format!("There is no folder {folder} on this PC."));
    }
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let _lock = Lock::take(base)?;
    let w = load(base)?;
    if w.projects
        .iter()
        .any(|p| p.cfg.name.eq_ignore_ascii_case(&name))
    {
        return Err(format!("There is already a project called {name}."));
    }
    let (what, mut next) = (one_line(&n.what), one_line(&n.next));
    if next.is_empty() {
        next = n.kind.first_step().to_owned();
    }
    let list_path = model::projects_file(base);
    let list = format!(
        "{}\n\n[[project]]\nname = {}\nwhat = {}\nstate = 'active'\nfolder = {}\nnotes_folder = {}\nnext = {}\n",
        read(&list_path)?.trim_end(),
        toml_string(&name),
        toml_string(&what),
        toml_string(&folder),
        toml_string(&format!("Projects\\{}", safe.trim())),
        toml_string(&next)
    );
    ProjectList::parse(&list)
        .map_err(|_| "That would break projects.toml. Nothing was changed.".to_owned())?;
    let dir = base.join("Projects").join(safe.trim());
    let note = dir.join("HANDOFF.md");
    if !note.exists() {
        let first = if next.is_empty() { "none" } else { &next };
        std::fs::create_dir_all(&dir)
            .and_then(|()| {
                std::fs::write(
                    &note,
                    format!(
                        "# HANDOFF: {name}\n\nWorking now: nobody\nNext step: {first}\nOpen questions:\n- none\n"
                    ),
                )
            })
            .map_err(|e| format!("Can't write {}: {e}", note.display()))?;
    }
    let work = (!folder.is_empty()).then(|| Path::new(&folder));
    if new_folder {
        std::fs::create_dir(&folder).map_err(|e| format!("Can't make {folder}: {e}"))?;
    }
    n.kind
        .write(&name, &dir, work)
        .map_err(|e| format!("Can't write the starting notes: {e}"))?;
    save(base, &name, &list_path, &list)?;
    Ok(name)
}

/// Add the sample project, with all its notes filled in.
pub fn add_sample(base: &Path) -> Res<String> {
    use crate::learn;
    let name = add_project(
        base,
        &NewProject {
            name: learn::SAMPLE_NAME.into(),
            what: learn::SAMPLE_WHAT.into(),
            ..Default::default()
        },
    )?;
    let w = load(base)?;
    let note = handoff_path(find(&w, &name)?)?;
    let dir = note.parent().ok_or("The sample has no notes folder.")?;
    learn::write_sample(dir).map_err(|e| format!("Can't write the sample's notes: {e}"))?;
    let f = Finish {
        who: "Claude Code".into(),
        did: learn::SAMPLE_DID.into(),
        next: learn::SAMPLE_NEXT.into(),
        questions: Some(vec![learn::SAMPLE_ASK.into()]),
        ..Default::default()
    };
    finish(base, &name, &f)?;
    Ok(name)
}

/// One line, so a value can never break the note's `Key: value` layout.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn key_of(line: &str) -> Option<String> {
    let t = line.trim().trim_start_matches(['-', '*', ' ']);
    let (k, _) = t.split_once(':')?;
    Some(
        k.trim_matches(['*', ' '])
            .replace(['\u{2019}', '\u{2018}'], "'")
            .to_lowercase(),
    )
}

/// Replace one key of the note's top block (added in template order when missing).
/// The free notes from the first `##` on are never touched.
fn set_key(lines: &mut Vec<String>, key: &str, value: &str, bullets: &[String]) {
    let top = |l: &[String]| {
        l.iter()
            .position(|x| x.trim_start().starts_with("##"))
            .unwrap_or(l.len())
    };
    let end = top(lines);
    let want = key.to_lowercase();
    let known = |l: &str| key_of(l).filter(|k| KEYS.iter().any(|x| x.to_lowercase() == *k));
    let mut new = vec![if value.is_empty() {
        format!("{key}:")
    } else {
        format!("{key}: {value}")
    }];
    new.extend(bullets.iter().map(|b| format!("- {b}")));
    if let Some(at) = (0..end).find(|&i| known(&lines[i]).is_some_and(|k| k == want)) {
        // The key's bullets (Open questions) go with it.
        let mut stop = at + 1;
        while stop < end
            && lines[stop].trim_start().starts_with(['-', '*'])
            && known(&lines[stop]).is_none()
        {
            stop += 1;
        }
        lines.splice(at..stop, new);
        return;
    }
    let rank = |k: &str| KEYS.iter().position(|x| x.to_lowercase() == k);
    let mine = rank(&want).unwrap_or(KEYS.len());
    let at = (0..end)
        .find(|&i| {
            known(&lines[i])
                .and_then(|k| rank(&k))
                .is_some_and(|r| r > mine)
        })
        .unwrap_or_else(|| {
            let mut e = end;
            while e > 0 && lines[e - 1].trim().is_empty() {
                e -= 1;
            }
            e
        });
    lines.splice(at..at, new);
}

/// Take one key's line out of the note's top block.
fn drop_key(lines: &mut Vec<String>, key: &str) {
    let want = key.to_lowercase();
    let end = lines
        .iter()
        .position(|x| x.trim_start().starts_with("##"))
        .unwrap_or(lines.len());
    if let Some(i) = (0..end).find(|&i| key_of(&lines[i]).is_some_and(|k| k == want)) {
        lines.remove(i);
    }
}

/// Split into lines, edit, and put back together with the same line endings and BOM.
fn edit_lines(text: &str, f: impl FnOnce(&mut Vec<String>)) -> String {
    let (bom, body) = match text.strip_prefix('\u{feff}') {
        Some(b) => ("\u{feff}", b),
        None => ("", text),
    };
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = body.lines().map(str::to_owned).collect();
    f(&mut lines);
    format!("{bom}{}{eol}", lines.join(eol))
}

fn toml_string(v: &str) -> String {
    if v.contains('\'') || v.chars().any(char::is_control) {
        toml::Value::String(v.to_owned()).to_string()
    } else {
        format!("'{v}'")
    }
}

/// Change simple `key = value` lines of one `[[project]]` block.
fn set_in_list(text: &str, project: &str, sets: &[(&str, String)]) -> Res<String> {
    let mut found = false;
    let out = edit_lines(text, |lines| {
        let starts: Vec<usize> = (0..lines.len())
            .filter(|&i| lines[i].trim_start().starts_with("[[project]]"))
            .collect();
        let value_of = |l: &str, key: &str| -> Option<String> {
            let (k, _) = l.split_once('=')?;
            if k.trim() != key {
                return None;
            }
            let t: toml::Table = toml::from_str(l).ok()?;
            Some(t.get(key)?.as_str()?.to_owned())
        };
        for (n, &s) in starts.iter().enumerate() {
            let end = starts.get(n + 1).copied().unwrap_or(lines.len());
            let Some(name_at) = (s..end)
                .find(|&i| value_of(&lines[i], "name").is_some_and(|v| v.trim() == project))
            else {
                continue;
            };
            found = true;
            let mut end = end;
            for (key, val) in sets {
                let line = format!("{key} = {val}");
                match (s..end).find(|&i| {
                    lines[i]
                        .split_once('=')
                        .is_some_and(|(k, _)| k.trim() == *key)
                }) {
                    Some(i) => lines[i] = line,
                    None => {
                        lines.insert(name_at + 1, line);
                        end += 1;
                    }
                }
            }
            break;
        }
    });
    if !found {
        return Err(format!("\"{project}\" was not found in projects.toml."));
    }
    Ok(out)
}

/// Only one `homebase` changes files at a time (two AIs can finish together).
struct Lock(PathBuf);

impl Lock {
    fn take(base: &Path) -> Res<Lock> {
        let path = base.join("homebase.lock.tmp");
        let started = Instant::now();
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Lock(path)),
                Err(e) if started.elapsed() > Duration::from_secs(10) => {
                    return Err(format!(
                        "Another homebase command is busy, or {} can't be written ({e}). Nothing was changed.",
                        path.display()
                    ));
                }
                Err(_) => {
                    // Left behind by a command that was stopped halfway.
                    let old = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|d| d > Duration::from_secs(60));
                    if old {
                        let _ = std::fs::remove_file(&path);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Read a whole file as text. Notes that aren't UTF-8 are refused, never garbled.
fn read(path: &Path) -> Res<String> {
    let b = std::fs::read(path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
    String::from_utf8(b).map_err(|_| {
        format!(
            "{} is not saved as UTF-8, so it was left alone. Update it by hand.",
            path.display()
        )
    })
}

/// Keep the old version, then save the new one. Backups never end in .md, or another program
/// would read them as current notes.
fn save(base: &Path, project: &str, path: &Path, new: &str) -> Res<()> {
    let fail = |e: std::io::Error| format!("Can't save {}: {e}", path.display());
    if path.exists() {
        let safe: String = project
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || " -_.".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dir = base.join("backups").join("homebase").join(safe.trim());
        std::fs::create_dir_all(&dir).map_err(fail)?;
        let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S%.3f");
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        std::fs::copy(path, dir.join(format!("{stamp} {name}.bak"))).map_err(fail)?;
    }
    fsutil::write_atomic(path, new).map_err(fail)
}

fn load(base: &Path) -> Res<model::World> {
    let w = model::load_world(base, None, false);
    match &w.list_error {
        Some(e) => Err(format!("{e} Fix projects.toml first; nothing was changed.")),
        None => Ok(w),
    }
}

/// The project with this name: exact first, then the only one that contains the words.
fn find<'a>(w: &'a model::World, name: &str) -> Res<&'a model::ProjectView> {
    let n = name.trim().to_lowercase();
    if let Some(p) = w.projects.iter().find(|p| p.cfg.name.to_lowercase() == n) {
        return Ok(p);
    }
    let hits: Vec<_> = w
        .projects
        .iter()
        .filter(|p| !n.is_empty() && p.cfg.name.to_lowercase().contains(&n))
        .collect();
    match hits.as_slice() {
        [p] => Ok(p),
        _ => {
            let names: Vec<_> = w.projects.iter().map(|p| p.cfg.name.as_str()).collect();
            Err(format!(
                "No single project matches \"{name}\". Names: {}",
                names.join(", ")
            ))
        }
    }
}

fn handoff_path(p: &model::ProjectView) -> Res<PathBuf> {
    p.handoff_path
        .clone()
        .or_else(|| p.notes_folder.path.as_ref().map(|d| d.join("HANDOFF.md")))
        .ok_or_else(|| format!("{} has no notes_folder in projects.toml.", p.cfg.name))
}

fn check_free(p: &model::ProjectView, who: &str, force: bool) -> Res<()> {
    let now = p.handoff.working_now.trim();
    if now.is_empty() || now.eq_ignore_ascii_case(who.trim()) || force {
        return Ok(());
    }
    Err(format!(
        "STOP: {} says \"{now}\" is working on it now. Ask the user before touching it. Nothing was changed. (Only if the user says it's fine: add --force.)",
        p.cfg.name
    ))
}

fn need(v: &str, what: &str) -> Res<String> {
    let v = one_line(v);
    if v.is_empty() {
        return Err(format!("{what} is needed. Nothing was changed."));
    }
    Ok(v)
}

/// Rewrite both snapshot files from what is on disk now.
pub fn snapshot(base: &Path) -> Res<bool> {
    let w = load(base)?;
    if !w.settings.write_snapshot {
        return Ok(false);
    }
    // Only today's focus is taken from the window's own file; it is never written here.
    let focus = std::fs::read_to_string(crate::state::state_path(base))
        .ok()
        .and_then(|t| serde_json::from_str::<crate::state::UiState>(&t).ok())
        .and_then(|s| s.focus);
    let json = model::snapshot_json(&w, focus.as_deref());
    model::write_snapshots(base, &w, &json).map_err(|e| format!("Can't write the snapshot: {e}"))
}

/// One project on one page, for an AI about to pick it up. Changes nothing.
pub fn show(base: &Path, project: &str) -> Res<String> {
    let w = load(base)?;
    let p = find(&w, project)?;
    let one = model::World {
        projects: vec![p.clone()],
        ..Default::default()
    };
    let all = model::overview_md(&one);
    let mut out = all
        .split_once("\n## ")
        .map(|(_, b)| b.to_owned())
        .unwrap_or(all);
    if !p.history.is_empty() {
        out.push_str("\nLately:\n");
        for e in p.history.iter().take(5) {
            out.push_str(&format!("- {} · {} · {}\n", e.when, e.who, e.did));
        }
    }
    Ok(out)
}

/// Put a name in "Working now", with the step it is on. Returns what to read next.
pub fn start(
    base: &Path,
    project: &str,
    who: &str,
    step: Option<&str>,
    force: bool,
) -> Res<String> {
    let who = need(who, "--who (your name)")?;
    let lock = Lock::take(base)?;
    let w = load(base)?;
    let p = find(&w, project)?;
    check_free(p, &who, force)?;
    let path = handoff_path(p)?;
    let old = if path.exists() {
        read(&path)?
    } else {
        format!("# HANDOFF: {}\n", p.cfg.name)
    };
    let step = step.map(one_line).filter(|s| !s.is_empty());
    // The same name checking in again (its next step) keeps the time it came.
    let again = p.handoff.working_now.eq_ignore_ascii_case(&who);
    let since = if again && !p.handoff.checked_in.is_empty() {
        p.handoff.checked_in.clone()
    } else {
        chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
    };
    let new = edit_lines(&old, |l| {
        set_key(l, "Working now", &who, &[]);
        match &step {
            Some(s) => set_key(l, "Step now", s, &[]),
            None => drop_key(l, "Step now"),
        }
        set_key(l, "Checked in", &since, &[]);
    });
    if handoff::parse_handoff(&new).working_now != crate::status::clean_long(&who) {
        return Err(format!(
            "{} has an unusual layout. Update it by hand; nothing was changed.",
            path.display()
        ));
    }
    save(base, &p.cfg.name, &path, &new)?;
    drop(lock);
    let mut out = format!(
        "{}: Working now is {who}.\nRead {}",
        p.cfg.name,
        path.display()
    );
    // Two chats of the same AI can use the same name, so the check above can't tell them
    // apart. Say so instead of blocking: the same chat checks in again all the time.
    if again {
        out.push_str(&format!(
            "\nNOTE: \"{who}\" was already checked in here (note last changed {}). If that wasn't this same chat, stop and ask the user. A name like \"Claude Code (website)\" keeps chats apart.",
            model::fmt_time(p.handoff_modified)
        ));
    }
    if let Some(s) = &p.status_path {
        out.push_str(&format!("\nThen {}", s.display()));
    }
    if let Some(n) = p.first_next() {
        out.push_str(&format!("\nNext step: {n}"));
    }
    after(base, out)
}

/// Write the end-of-session hand-off, its history line and the project's list lines.
pub fn finish(base: &Path, project: &str, f: &Finish) -> Res<String> {
    let who = need(&f.who, "--who (your name)")?;
    let did = need(&f.did, "--did (what is really done and checked)")?;
    let next = need(&f.next, "--next (one exact next step)")?;
    let lock = Lock::take(base)?;
    let w = load(base)?;
    let p = find(&w, project)?;
    check_free(p, &who, f.force)?;
    let path = handoff_path(p)?;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();

    // Work everything out first, so a problem leaves every file as it was.
    let old = if path.exists() {
        read(&path)?
    } else {
        format!("# HANDOFF: {}\n", p.cfg.name)
    };
    let new = edit_lines(&old, |l| {
        set_key(l, "Last worked by", &who, &[]);
        set_key(l, "When", &now, &[]);
        set_key(l, "Working now", "nobody", &[]);
        drop_key(l, "Step now");
        drop_key(l, "Checked in");
        if let Some(d) = &f.doing {
            set_key(l, "Doing", &one_line(d), &[]);
        }
        set_key(l, "Last step finished", &did, &[]);
        set_key(l, "Next step", &next, &[]);
        if let Some(q) = &f.questions {
            let q: Vec<String> = q
                .iter()
                .map(|x| one_line(x))
                .filter(|x| !x.is_empty())
                .collect();
            set_key(
                l,
                "Open questions",
                "",
                if q.is_empty() { &NONE } else { &q },
            );
        }
        if let Some(d) = &f.dont {
            set_key(l, "Don't", &one_line(d), &[]);
        }
        if let Some(d) = &f.files {
            set_key(l, "Files touched", &one_line(d), &[]);
        }
    });
    let back = handoff::parse_handoff(&new);
    if !back.working_now.is_empty() || back.next_step.is_empty() || back.last_worked_by.is_empty() {
        return Err(format!(
            "{} has an unusual layout. Update it by hand; nothing was changed.",
            path.display()
        ));
    }

    let hist_path = path.with_file_name("HANDOFF-HISTORY.md");
    let hist_new = add_history(
        &hist_path,
        &p.cfg.name,
        format!("- {now} · {who} · {did}; next: {next}"),
    )?;

    let list_path = model::projects_file(base);
    let list_old = read(&list_path)?;
    let mut sets = vec![("next", toml_string(&next))];
    if let Some(s) = f.state {
        sets.push(("state", toml_string(&s.label().to_lowercase())));
    }
    if let Some(v) = &f.waiting_on {
        sets.push(("waiting_on", toml_string(&one_line(v))));
    }
    let list_new = set_in_list(&list_old, &p.cfg.name, &sets)?;
    let same_names = |l: &ProjectList| {
        l.projects
            .iter()
            .map(|x| x.name.clone())
            .collect::<Vec<_>>()
    };
    let before = ProjectList::parse(&list_old).map_err(|e| e.message)?;
    match ProjectList::parse(&list_new) {
        Ok(l) if same_names(&l) == same_names(&before) => {}
        _ => return Err("The change would break projects.toml. Nothing was changed.".into()),
    }

    save(base, &p.cfg.name, &path, &new)?;
    save(base, &p.cfg.name, &hist_path, &hist_new)?;
    save(base, &p.cfg.name, &list_path, &list_new)?;
    drop(lock);
    let mut out = format!(
        "{}: hand-off, history and project list updated.",
        p.cfg.name
    );
    match &p.status_path {
        Some(s) => out.push_str(&format!(
            "\nStill yours to do: tick off what you finished in {}",
            s.display()
        )),
        None => out.push_str("\nThis project has no status checklist."),
    }
    after(base, out)
}

/// Read the hand-off note a chat AI wrote (it can't save files itself). `project` is the
/// one the user is saving it to; a note that names another project is refused.
pub fn from_pasted(text: &str, project: &str) -> Res<Finish> {
    let text: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("```"))
        .collect::<Vec<_>>()
        .join("\n");
    // Anything the chat said before the note is left out.
    let title = text
        .lines()
        .position(|l| l.trim_start().to_uppercase().starts_with("# HANDOFF"));
    let body = match title {
        Some(i) => text.lines().skip(i).collect::<Vec<_>>().join("\n"),
        None => text,
    };
    if title.is_some()
        && let Some((_, name)) = body.lines().next().unwrap_or_default().split_once(':')
    {
        let name = crate::status::clean_inline(name);
        if !name.is_empty() && !name.eq_ignore_ascii_case(project.trim()) {
            return Err(format!(
                "This note is for \"{name}\", not \"{project}\". Nothing was saved."
            ));
        }
    }
    let h = handoff::parse_handoff(&body);
    for (v, key) in [
        (&h.last_worked_by, "Last worked by"),
        (&h.last_step, "Last step finished"),
        (&h.next_step, "Next step"),
    ] {
        if v.is_empty() {
            return Err(format!(
                "The note has no \"{key}:\" line. Ask the chat for the whole hand-off note in the hub's format."
            ));
        }
    }
    let some = |v: String| (!v.is_empty()).then_some(v);
    let has_questions = body
        .lines()
        .any(|l| key_of(l).is_some_and(|k| k == "open questions"));
    Ok(Finish {
        who: h.last_worked_by,
        did: h.last_step,
        next: h.next_step,
        doing: some(h.doing),
        questions: has_questions.then_some(h.open_questions),
        dont: some(h.dont),
        files: some(h.files_touched),
        ..Default::default()
    })
}

/// Change only a project's state (the user's button in the window), with a history line so every
/// AI sees it.
pub fn set_state(base: &Path, project: &str, to: State) -> Res<String> {
    let lock = Lock::take(base)?;
    let w = load(base)?;
    let p = find(&w, project)?;
    let from = p.cfg.state;
    if from == to {
        return Ok(format!("{} is already {}.", p.cfg.name, to.label()));
    }
    let now = chrono::Local::now();
    let mut sets = vec![("state", toml_string(&to.label().to_lowercase()))];
    match to {
        State::Done => sets.push((
            "waiting_on",
            toml_string(&format!(
                "Done for now ({}). It may come back later if issues show up.",
                now.format("%b %-d")
            )),
        )),
        // What it waited for no longer holds once it's being worked on again.
        State::Active if !p.cfg.waiting_on.is_empty() => {
            sets.push(("waiting_on", toml_string("")));
        }
        _ => {}
    }
    let list_path = model::projects_file(base);
    let list_new = set_in_list(&read(&list_path)?, &p.cfg.name, &sets)?;
    ProjectList::parse(&list_new)
        .map_err(|_| "The change would break projects.toml. Nothing was changed.".to_owned())?;
    let hist = match handoff_path(p) {
        Ok(h) if h.exists() => {
            let hist = h.with_file_name("HANDOFF-HISTORY.md");
            let line = format!(
                "- {} · You (Home Base) · State changed from {} to {}",
                now.format("%Y-%m-%d %H:%M"),
                from.label(),
                to.label()
            );
            Some((add_history(&hist, &p.cfg.name, line)?, hist))
        }
        _ => None,
    };
    save(base, &p.cfg.name, &list_path, &list_new)?;
    if let Some((text, path)) = hist {
        save(base, &p.cfg.name, &path, &text)?;
    }
    drop(lock);
    after(base, format!("{} is now {}.", p.cfg.name, to.label()))
}

/// The history note's text with one more line at the top of its list.
fn add_history(path: &Path, project: &str, line: String) -> Res<String> {
    let old = if path.exists() {
        read(path)?
    } else {
        format!("# HANDOFF history: {project}\n\nNewest first. One line per session.\n")
    };
    Ok(edit_lines(&old, |l| {
        match l.iter().position(|x| x.starts_with("- ")) {
            Some(i) => l.insert(i, line),
            None => {
                if l.last().is_some_and(|x| !x.trim().is_empty()) {
                    l.push(String::new());
                }
                l.push(line);
            }
        }
    }))
}

static NONE: std::sync::LazyLock<Vec<String>> =
    std::sync::LazyLock::new(|| vec!["none".to_owned()]);

/// The notes are saved by now; a snapshot problem is reported, not treated as failure.
fn after(base: &Path, mut out: String) -> Res<String> {
    if let Err(e) = snapshot(base) {
        out.push_str(&format!("\nWARNING: {e}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "# HANDOFF: P\r\n\r\nLast worked by: ChatGPT\r\nWhen: 2026-12-20\r\nWorking now: nobody\r\nDoing: a thing\r\nLast step finished: old\r\nNext step: old next\r\nOpen questions:\r\n- one?\r\n- two?\r\nDon't: touch `x`\r\nFiles touched: none\r\n\r\n## Notes\r\nNext step: not this one\r\nkeep me\r\n";

    fn setup(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hb-update-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("P")).unwrap();
        std::fs::write(d.join("P/HANDOFF.md"), NOTE).unwrap();
        std::fs::write(
            d.join("P/HANDOFF-HISTORY.md"),
            "# History\n\nNewest first.\n\n- old line\n",
        )
        .unwrap();
        std::fs::write(
            d.join("projects.toml"),
            "# my comment\n[settings]\nrefresh_seconds = 30\n\n[[project]]\nname = 'Other'\nnext = 'leave'\n\n[[project]]\nname = 'Proj P'\nstate = 'active' \nnotes_folder = 'P'\nnext = 'old'\n# tail comment\n",
        )
        .unwrap();
        d
    }

    fn fin() -> Finish {
        Finish {
            who: "Claude Code".into(),
            did: "built it,\n all tests pass".into(),
            next: "Open the user's app: D:\\x\\y.exe".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_chats_note_is_saved_like_a_check_out() {
        let d = setup("paste");
        let note = "Sure, here it is:\n```\n# HANDOFF: Proj P\nLast worked by: ChatGPT\nWhen: whenever\nWorking now: nobody\nLast step finished: wrote the plan\nNext step: build it\nOpen questions:\n- none\n```\nAnything else?";
        let f = from_pasted(note, "Proj P").unwrap();
        assert_eq!(f.questions, Some(vec![]));
        assert_eq!((f.doing.as_ref(), f.dont.as_ref()), (None, None));
        finish(&d, "Proj P", &f).unwrap();
        let n = std::fs::read_to_string(d.join("P/HANDOFF.md")).unwrap();
        assert!(n.contains("Last worked by: ChatGPT\r\n") && n.contains("Next step: build it"));
        assert!(n.contains("- none") && !n.contains("one?") && n.contains("keep me"));
        assert!(from_pasted(note, "Other").unwrap_err().contains("Proj P"));
        assert!(
            from_pasted("hello", "Proj P")
                .unwrap_err()
                .contains("Last worked by")
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_state_button_changes_only_its_project() {
        let d = setup("state");
        set_state(&d, "Proj P", State::Done).unwrap();
        let l = ProjectList::load(&d.join("projects.toml")).unwrap();
        assert_eq!(l.projects[1].state, State::Done);
        assert!(l.projects[1].waiting_on.starts_with("Done for now ("));
        assert_eq!(l.projects[1].next, "old");
        assert_eq!(l.projects[0].state, State::Active);
        let h = std::fs::read_to_string(d.join("P/HANDOFF-HISTORY.md")).unwrap();
        assert!(h.contains("You (Home Base) · State changed from Active to Done"));
        assert_eq!(
            std::fs::read_to_string(d.join("P/HANDOFF.md")).unwrap(),
            NOTE
        );
        set_state(&d, "Proj P", State::Active).unwrap();
        let l = ProjectList::load(&d.join("projects.toml")).unwrap();
        assert_eq!(l.projects[1].waiting_on, "");
        assert!(
            set_state(&d, "Proj P", State::Active)
                .unwrap()
                .contains("already")
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_same_name_twice_is_pointed_out() {
        let d = setup("twice");
        assert!(
            !start(&d, "Proj P", "Code", None, false)
                .unwrap()
                .contains("NOTE:")
        );
        assert!(
            start(&d, "Proj P", "code", None, false)
                .unwrap()
                .contains("NOTE:")
        );
        assert!(
            start(&d, "Proj P", "ChatGPT", None, false)
                .unwrap_err()
                .contains("STOP")
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn start_then_finish_updates_everything_and_keeps_the_rest() {
        let d = setup("all");
        start(&d, "proj p", "Claude Code", None, false).unwrap();
        let t = std::fs::read_to_string(d.join("P/HANDOFF.md")).unwrap();
        let since = handoff::parse_handoff(&t).checked_in;
        assert!(crate::activity::parse_when(&since).is_some());
        assert_eq!(
            t,
            NOTE.replace(
                "Working now: nobody",
                &format!("Working now: Claude Code\r\nChecked in: {since}")
            )
        );

        // The step shows up, changes with the next start, and goes away when left out.
        let note = || std::fs::read_to_string(d.join("P/HANDOFF.md")).unwrap();
        let step = |s| start(&d, "Proj P", "Claude Code", s, false).unwrap();
        step(Some("paint\n the cat"));
        assert!(
            note().contains("Working now: Claude Code\r\nStep now: paint the cat\r\nChecked in:")
        );
        step(Some("feed the cat"));
        assert_eq!(handoff::parse_handoff(&note()).step_now, "feed the cat");
        assert!(!note().contains("paint"));
        step(None);
        assert_eq!(note(), t);
        step(Some("last one"));

        let mut f = fin();
        f.state = Some(State::Waiting);
        f.waiting_on = Some("the user's OK".into());
        f.questions = Some(vec![]);
        finish(&d, "Proj P", &f).unwrap();
        let t = std::fs::read_to_string(d.join("P/HANDOFF.md")).unwrap();
        assert!(!t.contains("Step now") && !t.contains("Checked in"));
        assert!(t.contains("Last step finished: built it, all tests pass\r\nNext step: Open the user's app: D:\\x\\y.exe\r\nOpen questions:\r\n- none\r\nDon't: touch `x`\r\n"), "{t}");
        assert!(t.ends_with("## Notes\r\nNext step: not this one\r\nkeep me\r\n"));
        assert!(!t.replace("\r\n", "").contains('\n'));

        let h = std::fs::read_to_string(d.join("P/HANDOFF-HISTORY.md")).unwrap();
        let (new, old) = (
            h.find("Claude Code · built").unwrap(),
            h.find("- old line").unwrap(),
        );
        assert!(new < old);

        let l = std::fs::read_to_string(d.join("projects.toml")).unwrap();
        assert!(
            l.contains("# my comment")
                && l.contains("# tail comment")
                && l.contains("next = 'leave'")
        );
        let l = ProjectList::parse(&l).unwrap();
        assert_eq!(l.projects[1].next, "Open the user's app: D:\\x\\y.exe");
        assert_eq!(l.projects[1].waiting_on, "the user's OK");
        assert_eq!(l.projects[1].state, State::Waiting);

        let md = std::fs::read_to_string(d.join(model::OVERVIEW_FILE)).unwrap();
        assert!(
            md.contains("## Proj P (Waiting)") && md.contains("Next step: Open the user's app")
        );
        assert!(d.join("homebase-snapshot.json").exists() && !d.join("homebase.lock.tmp").exists());
        let kept = std::fs::read_dir(d.join("backups/homebase/Proj P"))
            .unwrap()
            .count();
        assert_eq!(kept, 8);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_project_is_added_with_its_note() {
        let d = setup("add");
        let mut n = NewProject {
            name: " Bob's game: 2 ".into(),
            next: "Draw the map".into(),
            ..Default::default()
        };
        assert_eq!(add_project(&d, &n).unwrap(), "Bob's game: 2");
        assert!(add_project(&d, &n).unwrap_err().contains("already"));
        n.name = "Other one".into();
        n.folder = "Q:\\not here".into();
        assert!(add_project(&d, &n).unwrap_err().contains("no folder"));
        n.kind = crate::learn::Kind::Game;
        assert!(add_project(&d, &n).unwrap_err().contains("no folder"));
        n.name = "Moon".into();
        n.next = String::new();
        n.folder = d.join("Moon work").to_string_lossy().into_owned();
        assert_eq!(add_project(&d, &n).unwrap(), "Moon");
        assert!(d.join("Moon work/Art").is_dir());
        let w = model::load_world(&d, None, false);
        assert_eq!(w.projects.len(), 4);
        assert!(w.projects[2].handoff_found && w.projects[3].handoff_found);
        assert!(w.projects[3].next[0].contains("GAME PLAN.md"));
        assert_eq!(w.projects[2].next, vec!["Draw the map"]);
        start(&d, "Bob's game: 2", "Claude", Some("map"), false).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_sample_comes_with_every_note() {
        let d = setup("sample");
        let hub = d.join("the hub");
        std::fs::create_dir_all(&hub).unwrap();
        let list = std::fs::read_to_string(d.join("projects.toml")).unwrap();
        let own = format!("[settings]\nhub = {}", toml_string(&hub.to_string_lossy()));
        std::fs::write(d.join("projects.toml"), list.replace("[settings]", &own)).unwrap();
        let name = add_sample(&d).unwrap();
        assert!(add_sample(&d).unwrap_err().contains("already"));
        let w = model::load_world(&d, None, false);
        let p = w.projects.iter().find(|p| p.cfg.name == name).unwrap();
        let dir = p.notes_folder.path.clone().unwrap();
        for (n, _) in crate::learn::SAMPLE_NOTES {
            assert!(dir.join(n).is_file(), "{n}");
        }
        assert_eq!(p.next, vec![crate::learn::SAMPLE_NEXT]);
        assert_eq!(p.history.len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn someone_elses_project_is_left_alone() {
        let d = setup("busy");
        start(&d, "Proj P", "ChatGPT", None, false).unwrap();
        let before = std::fs::read(d.join("P/HANDOFF.md")).unwrap();
        assert!(
            start(&d, "Proj P", "Claude Code", None, false)
                .unwrap_err()
                .starts_with("STOP")
        );
        assert!(
            finish(&d, "Proj P", &fin())
                .unwrap_err()
                .starts_with("STOP")
        );
        assert_eq!(std::fs::read(d.join("P/HANDOFF.md")).unwrap(), before);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn bad_input_changes_nothing() {
        let d = setup("bad");
        let list = std::fs::read(d.join("projects.toml")).unwrap();
        assert!(finish(&d, "nope", &fin()).is_err());
        assert!(
            finish(
                &d,
                "Proj P",
                &Finish {
                    next: "  ".into(),
                    ..fin()
                }
            )
            .is_err()
        );
        assert!(
            finish(
                &d,
                "Proj P",
                &Finish {
                    next: "none".into(),
                    ..fin()
                }
            )
            .is_err()
        );
        assert_eq!(
            std::fs::read_to_string(d.join("P/HANDOFF.md")).unwrap(),
            NOTE
        );
        assert_eq!(std::fs::read(d.join("projects.toml")).unwrap(), list);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn missing_note_and_missing_keys_are_added_in_order() {
        let d = setup("new");
        std::fs::remove_file(d.join("P/HANDOFF.md")).unwrap();
        std::fs::remove_file(d.join("P/HANDOFF-HISTORY.md")).unwrap();
        finish(&d, "Proj P", &fin()).unwrap();
        let t = std::fs::read_to_string(d.join("P/HANDOFF.md")).unwrap();
        let at = |k: &str| t.find(k).unwrap();
        assert!(at("Last worked by:") < at("When:") && at("When:") < at("Working now: nobody"));
        assert!(
            at("Working now:") < at("Last step finished:")
                && at("Last step finished:") < at("Next step:")
        );
        assert!(d.join("P/HANDOFF-HISTORY.md").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
