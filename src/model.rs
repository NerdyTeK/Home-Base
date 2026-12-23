//! Loads the project list, every status note and the inbox into one picture of
//! everything. Runs off the window's thread so a slow or missing drive never freezes
//! the window.

use crate::activity::{self, Entry};
use crate::config::{self, Project, ProjectList, Settings, State};
use crate::feeds::{self, FeedItem};
use crate::handoff::{self, Handoff};
use crate::status::{self, StatusInfo};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// One place on disk, with whether it was found.
#[derive(Debug, Clone)]
pub struct Place {
    pub raw: String,
    pub path: Option<PathBuf>,
    pub found: bool,
}

impl Place {
    fn new(raw: &str, base: &Path) -> Self {
        let path = config::expand_path(raw, base);
        let found = path.as_deref().is_some_and(Path::exists);
        Self {
            raw: raw.trim().to_owned(),
            path,
            found,
        }
    }
    pub fn is_set(&self) -> bool {
        self.path.is_some()
    }
}

/// Where the "Next" text came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NextSource {
    Handoff,
    StatusNote,
    ProjectList,
    None,
}

/// Everything the window shows about one project.
#[derive(Debug, Clone)]
pub struct ProjectView {
    pub cfg: Project,
    pub folder: Place,
    pub notes_folder: Place,
    pub app: Place,
    pub handoff_path: Option<PathBuf>,
    pub handoff_found: bool,
    pub handoff_modified: Option<SystemTime>,
    pub handoff: Handoff,
    /// Files in the project folder changed more than an hour after the hand-off note.
    pub handoff_stale: bool,
    pub status_path: Option<PathBuf>,
    pub status_found: bool,
    pub status_modified: Option<SystemTime>,
    pub status: StatusInfo,
    pub links: Vec<(String, Place)>,
    pub next: Vec<String>,
    pub next_source: NextSource,
    /// The status note is also another project's, so its steps are not shown as this one's.
    pub status_shared: bool,
    /// The newest lines of HANDOFF-HISTORY.md.
    pub history: Vec<Entry>,
}

/// An AI that checked in this long ago and never came back may have forgotten to check out.
pub const LONG_CHECK_IN_SECS: u64 = 12 * 3600;

impl ProjectView {
    /// Somebody is checked in, but the hand-off note hasn't been touched for a long time.
    pub fn check_in_age(&self) -> Option<u64> {
        if self.handoff.working_now.is_empty() {
            return None;
        }
        self.handoff_modified?.elapsed().ok().map(|d| d.as_secs())
    }
    /// Somebody is on it right now (a check-in that went quiet for too long doesn't count).
    pub fn is_working(&self) -> bool {
        !self.handoff.working_now.is_empty()
            && self.check_in_age().is_none_or(|a| a <= LONG_CHECK_IN_SECS)
    }
    /// Checked in, then nothing for so long that the check-out was probably forgotten.
    pub fn forgot_check_out(&self) -> bool {
        !self.handoff.working_now.is_empty() && !self.is_working()
    }
    /// The state every label and group goes by: Active while somebody works on it, its own
    /// state (the one in projects.toml, which stays as it is) the rest of the time.
    pub fn slot(&self) -> State {
        if self.is_working() {
            State::Active
        } else {
            self.cfg.state
        }
    }
    /// "Active", or "Active now, own state Paused" while somebody works on a paused one.
    pub fn state_text(&self) -> String {
        if self.slot() == self.cfg.state {
            self.cfg.state.label().to_owned()
        } else {
            format!("Active now, own state {}", self.cfg.state.label())
        }
    }
    /// What the one who is on it is doing: the step it checked in with, or else the
    /// project's next step.
    pub fn step(&self) -> String {
        if !self.handoff.step_now.is_empty() {
            return self.handoff.step_now.clone();
        }
        match self.first_next() {
            Some(n) => format!("Next step: {n}"),
            None => "No step written down".to_owned(),
        }
    }
    /// Seconds since the check-in (since the note was saved when no time is written).
    pub fn on_it_for(&self) -> Option<u64> {
        activity::parse_when(&self.handoff.checked_in)
            .map(activity::secs_since)
            .or_else(|| self.check_in_age())
    }
    /// Places named in the list that are not on the disk.
    pub fn missing_places(&self) -> Vec<(&str, &Place)> {
        let mut v = vec![
            ("Folder", &self.folder),
            ("Notes folder", &self.notes_folder),
            ("App", &self.app),
        ];
        v.extend(self.links.iter().map(|(n, p)| (n.as_str(), p)));
        v.retain(|(_, p)| p.is_set() && !p.found);
        v
    }
    pub fn first_next(&self) -> Option<&str> {
        self.next.first().map(String::as_str)
    }
}

/// The whole picture, made fresh on every refresh.
#[derive(Debug, Clone, Default)]
pub struct World {
    pub settings: Settings,
    pub projects: Vec<ProjectView>,
    pub news: Vec<FeedItem>,
    pub problems: Vec<String>,
    /// Set when projects.toml could not be read; the last good list is kept in that case.
    pub list_error: Option<String>,
    pub first_run: bool,
    pub inbox_dir: PathBuf,
    pub hub: Option<Place>,
    pub loaded_at: Option<SystemTime>,
    /// The list as read, set only when projects.toml had no mistakes.
    pub good_list: Option<ProjectList>,
    /// Every project's history in one list, newest first.
    pub activity: Vec<Entry>,
    pub drives: Vec<crate::drives::Drive>,
    /// The notes every AI needs, and whether they are there.
    pub hub_files: Vec<(&'static str, Place)>,
}

/// What an AI needs from the hub to pick up any project.
const HUB_FILES: &[(&str, &str)] = &[
    ("Start page", "00 START HERE.md"),
    ("Rules", "01 RULES FOR EVERY AI.md"),
    ("Hand-off template", "02 HANDOFF TEMPLATE.md"),
    ("Pointer for Claude Code", "CLAUDE.md"),
    ("Pointer for Codex", "AGENTS.md"),
    ("Check-in tool", "homebase.exe"),
    ("Project list", "projects.toml"),
    ("Overview of everything", "00 WHERE EVERYTHING STANDS.md"),
];

pub fn projects_file(base: &Path) -> PathBuf {
    base.join(config::PROJECTS_FILE)
}

/// How long a look through a project's folder counts. Notes are checked every time.
const SCAN_KEEPS: Duration = Duration::from_secs(300);

/// What the last look found, so the next one reads only the notes that changed and doesn't
/// walk through every project folder again.
#[derive(Default)]
pub struct Cache {
    notes: HashMap<PathBuf, (SystemTime, u64, String)>,
    scans: HashMap<PathBuf, (Instant, Option<SystemTime>)>,
}

impl Cache {
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    fn note(&mut self, path: &Path) -> std::io::Result<(String, Option<SystemTime>)> {
        let m = std::fs::metadata(path)?;
        let stamp = m.modified().ok();
        if let Some((t, len, text)) = self.notes.get(path)
            && Some(*t) == stamp
            && *len == m.len()
        {
            return Ok((text.clone(), stamp));
        }
        let (text, modified) = status::read_note(path)?;
        if let Some(t) = stamp {
            self.notes
                .insert(path.to_owned(), (t, m.len(), text.clone()));
        }
        Ok((text, modified))
    }

    fn newest_change(&mut self, dir: &Path, skip: Option<&Path>) -> Option<SystemTime> {
        if let Some((at, found)) = self.scans.get(dir)
            && at.elapsed() < SCAN_KEEPS
        {
            return *found;
        }
        let found = handoff::newest_change(dir, skip, STALE_SCAN_BUDGET);
        self.scans.insert(dir.to_owned(), (Instant::now(), found));
        found
    }
}

/// Load everything, with nothing remembered from before.
pub fn load_world(base: &Path, last_good: Option<&ProjectList>, may_create: bool) -> World {
    load_world_with(base, last_good, may_create, &mut Cache::default())
}

/// Load the list. Writes the starting list on first run. `last_good` is reused when
/// the file has a mistake, so the window keeps showing projects.
pub fn load_world_with(
    base: &Path,
    last_good: Option<&ProjectList>,
    may_create: bool,
    cache: &mut Cache,
) -> World {
    let mut world = World::default();
    let list_path = projects_file(base);
    // Only on start-up, and never over a file that exists (even for a moment while an
    // editor is saving it).
    if may_create
        && matches!(std::fs::metadata(&list_path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    {
        use std::io::Write;
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&list_path)
            .and_then(|mut f| f.write_all(crate::defaults::DEFAULT_PROJECTS_TOML.as_bytes()));
        match made {
            Ok(()) => {
                world.first_run = true;
                write_starter_notes(base, &mut world.problems);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => world.problems.push(format!(
                "Could not create {}: {e}. Showing the starting list.",
                list_path.display()
            )),
        }
    }
    let list = match ProjectList::load(&list_path) {
        Ok(l) => {
            world.good_list = Some(l.clone());
            l
        }
        Err(e) => {
            world.list_error = Some(e.message);
            match last_good {
                Some(l) => l.clone(),
                None => {
                    ProjectList::parse(crate::defaults::DEFAULT_PROJECTS_TOML).unwrap_or_default()
                }
            }
        }
    };

    world.settings = list.settings.clone();
    world.inbox_dir =
        config::expand_path(&list.settings.inbox, base).unwrap_or_else(|| base.join("inbox"));
    if !list.settings.hub.trim().is_empty() {
        world.hub = Some(Place::new(&list.settings.hub, base));
    } else {
        // The notes live next to the app unless the list says otherwise.
        world.hub = Some(Place {
            raw: String::new(),
            path: Some(base.to_owned()),
            found: base.exists(),
        });
    }

    for cfg in &list.projects {
        world.projects.push(load_project(cfg, base, cache));
    }
    settle_next_steps(&mut world.projects);
    for p in &world.projects {
        world.activity.extend(p.history.iter().cloned());
    }
    world.activity.sort_by_key(|e| std::cmp::Reverse(e.time));
    let paths = world.projects.iter().filter_map(|p| p.folder.path.clone());
    world.drives = crate::drives::read(paths);
    if let Some(hub) = world.hub.as_ref().and_then(|h| h.path.clone()) {
        world.hub_files = HUB_FILES
            .iter()
            .map(|(n, f)| (*n, Place::new(f, &hub)))
            .collect();
    }

    let (news, problems) = feeds::read_inbox(&world.inbox_dir);
    world.news = news;
    world.problems.extend(problems);
    world.loaded_at = Some(SystemTime::now());
    world
}

/// The notes every AI reads. A file that is already there is never touched.
fn write_starter_notes(base: &Path, problems: &mut Vec<String>) {
    use std::io::Write;
    for (name, text) in crate::defaults::STARTER_NOTES {
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(base.join(name))
            .and_then(|mut f| f.write_all(text.as_bytes()));
        if let Err(e) = made
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            problems.push(format!("Could not write {name}: {e}"));
        }
    }
}

/// Entries looked at when checking whether files changed after the hand-off note.
const STALE_SCAN_BUDGET: usize = 4000;
/// Grace time before a hand-off note counts as out of date.
const STALE_GRACE_SECS: u64 = 3600;

/// Put each project's next steps together: the hand-off note's exact step, then the status
/// note's, then the one in the list. A status note that several projects name, and the open
/// boxes of a finished project, are not this project's next steps.
fn settle_next_steps(projects: &mut [ProjectView]) {
    let real = |p: &ProjectView| {
        let s = p.status_path.as_ref().filter(|_| p.status_found)?;
        Some(std::fs::canonicalize(s).unwrap_or_else(|_| s.clone()))
    };
    let notes: Vec<Option<PathBuf>> = projects.iter().map(real).collect();
    for (i, p) in projects.iter_mut().enumerate() {
        p.status_shared =
            notes[i].is_some() && notes.iter().filter(|n| **n == notes[i]).count() > 1;
        let own = p.handoff.next_step.clone();
        let listed = p.cfg.next.trim().to_owned();
        let only_own = p.status_shared || p.cfg.state == State::Done;
        p.next.clear();
        p.next_source = NextSource::None;
        if !own.is_empty() {
            p.next.push(own);
            p.next_source = NextSource::Handoff;
        }
        if only_own && p.next.is_empty() && !listed.is_empty() {
            p.next.push(listed.clone());
            p.next_source = NextSource::ProjectList;
        }
        if !only_own || p.next.is_empty() {
            for n in &p.status.next {
                if p.next_source == NextSource::None {
                    p.next_source = NextSource::StatusNote;
                }
                if !p.next.iter().any(|x| x.eq_ignore_ascii_case(n))
                    && p.next.len() < status::MAX_NEXT
                {
                    p.next.push(n.clone());
                }
            }
        }
        if p.next.is_empty() && !listed.is_empty() {
            p.next.push(listed);
            p.next_source = NextSource::ProjectList;
        }
        if p.status_shared {
            p.status = StatusInfo::default();
        }
    }
}

fn load_project(cfg: &Project, base: &Path, cache: &mut Cache) -> ProjectView {
    let folder = Place::new(&cfg.folder, base);
    let notes_folder = Place::new(&cfg.notes_folder, base);
    let app = Place::new(&cfg.app, base);
    let mut search: Vec<&Path> = Vec::new();
    for pl in [&notes_folder, &folder] {
        if let Some(p) = pl.path.as_deref().filter(|_| pl.found) {
            search.push(p);
        }
    }

    // Hand-off note.
    let explicit = config::expand_path(&cfg.handoff_file, base);
    let handoff_path = handoff::find_handoff(explicit.as_deref(), &search);
    let mut handoff_found = false;
    let mut handoff_modified = None;
    let mut ho = Handoff::default();
    if let Some(p) = &handoff_path
        && let Ok((text, modified)) = cache.note(p)
    {
        handoff_found = true;
        handoff_modified = modified;
        ho = handoff::parse_handoff(&text);
    }
    // Status note.
    // The list's status_file wins, then the path the hand-off note names.
    let explicit = config::expand_path(&cfg.status_file, base)
        .or_else(|| config::expand_path(&ho.status_checklist, base));
    let status_path = status::find_status_file(explicit.as_deref(), &search);
    let mut status_found = false;
    let mut status_modified = None;
    let mut info = StatusInfo::default();
    if let Some(p) = &status_path
        && let Ok((text, modified)) = cache.note(p)
    {
        status_found = true;
        status_modified = modified;
        info = status::parse_status(&text);
    }

    let handoff_stale = match (
        handoff_modified,
        folder
            .path
            .as_deref()
            .filter(|_| folder.found && cfg.check_handoff_age),
    ) {
        (Some(h), Some(dir)) => cache
            .newest_change(dir, handoff_path.as_deref())
            .and_then(|n| n.duration_since(h).ok())
            .is_some_and(|d| d.as_secs() > STALE_GRACE_SECS),
        _ => false,
    };

    let history = handoff_path
        .as_ref()
        .and_then(|h| cache.note(&h.with_file_name("HANDOFF-HISTORY.md")).ok())
        .map(|(t, _)| activity::parse_history(&cfg.name, &t))
        .unwrap_or_default();
    let links = cfg
        .links
        .iter()
        .map(|l| (l.name.clone(), Place::new(&l.path, base)))
        .collect();
    ProjectView {
        cfg: cfg.clone(),
        folder,
        notes_folder,
        app,
        handoff_path,
        handoff_found,
        handoff_modified,
        handoff: ho,
        handoff_stale,
        status_path,
        status_found,
        status_modified,
        status: info,
        links,
        next: Vec::new(),
        next_source: NextSource::None,
        status_shared: false,
        history,
    }
}

/// The text the user pastes into Claude, ChatGPT or another AI to pick a project up.
pub fn start_prompt(world: &World, p: &ProjectView) -> String {
    let mut s = format!("You're picking up my project \"{}\".", p.cfg.name);
    s.push_str(" Check Home Base first, now and every time you start a new step or come back to this. Before doing anything:\n");
    let mut n = 1;
    let mut step = |s: &mut String, text: String| {
        s.push_str(&format!("{n}. {text}\n"));
        n += 1;
    };
    if let Some(hub) = world.hub.as_ref().and_then(|h| h.path.as_ref()) {
        step(
            &mut s,
            format!(
                "Read {} and follow it.",
                hub.join("00 START HERE.md").display()
            ),
        );
        step(
            &mut s,
            format!("Read {}.", hub.join("01 RULES FOR EVERY AI.md").display()),
        );
    }
    if let Some(hub) = world.hub.as_ref().and_then(|h| h.path.as_ref()) {
        step(
            &mut s,
            format!(
                "Run \"{}\" show \"{}\" (or list for every project). If somebody else is working on it now, stop and ask me.",
                hub.join("homebase.exe").display(),
                p.cfg.name
            ),
        );
    }
    if let Some(h) = &p.handoff_path {
        step(
            &mut s,
            format!(
                "Read the hand-off note {} and keep going from its Next step.",
                h.display()
            ),
        );
    }
    if let Some(st) = &p.status_path {
        step(
            &mut s,
            format!("Read the status checklist {}.", st.display()),
        );
    }
    if let Some(f) = &p.folder.path {
        step(&mut s, format!("The project folder is {}.", f.display()));
    }
    if let Some(first) = p.next.first() {
        step(&mut s, format!("Where it should go next: {first}"));
    }
    s.push_str("Tell me in two lines what you'll do first, and wait for my OK before running anything on my PC.\n");
    s.push_str("While you work, put your name in \"Working now\" in the hand-off note. Use a name that tells your chat apart, like \"Claude Code (website)\" or \"ChatGPT\". After every finished step, not only at the end: update the hand-off note (same format), its status checklist and any other note the step changed, set \"Working now: nobody\" and put your name in \"Last worked by\". Still going on? Put your name back in \"Working now\".\n");
    if let Some(hub) = world.hub.as_ref().and_then(|h| h.path.as_ref()) {
        s.push_str(&format!(
            "The easy way to do that: run \"{}\" with start and finish (see 00 START HERE.md). It updates the hand-off note, its history, projects.toml and the overview.\n",
            hub.join("homebase.exe").display()
        ));
    }
    // Chat AIs that can't open files on the PC get the note itself.
    if let Some(h) = p.handoff_path.as_ref().filter(|_| p.handoff_found)
        && let Ok((text, _)) = status::read_note(h)
    {
        let text: String = text.chars().take(PROMPT_NOTE_CHARS).collect();
        s.push_str(
            "\nIf you can't open files on my PC, here is the hand-off note as it is now:\n\n",
        );
        s.push_str(text.trim());
        s.push('\n');
        s.push_str("\nThen give me the whole updated note after every finished step, in the same format. I save it with \"Save an update\" in Home Base.\n");
    }
    s
}

/// The text for an AI that has no project yet. `whole` puts the notes themselves in it, for
/// a chat that can't open files on the PC.
pub fn catch_up_prompt(world: &World, whole: bool) -> String {
    let Some(hub) = world.hub.as_ref().and_then(|h| h.path.as_ref()) else {
        return "The hub folder is not set in projects.toml.".into();
    };
    let start = hub.join("00 START HERE.md");
    let rules = hub.join("01 RULES FOR EVERY AI.md");
    if !whole {
        return format!(
            "My shared notes are in {}. Before doing anything:\n1. Read {} and follow it.\n2. Read {}.\n3. Run \"{}\" list to see every project, who is on it and its next step.\nThen tell me in two lines what you see and ask me which project to pick up. Don't run or change anything before I answer.\n",
            hub.display(),
            start.display(),
            rules.display(),
            hub.join("homebase.exe").display()
        );
    }
    let mut s = String::from(
        "You can't open files on my PC, so here are my shared notes: the start page, the rules, and where every project stands. Read them, tell me in two lines what you see, and ask me which project to pick up. When we finish a step, give me the project's whole hand-off note in the format of its top lines (Last worked by, When, Working now, Doing, Last step finished, Next step, Open questions, Don't, Files touched) so I can save it in Home Base.\n",
    );
    for p in [&start, &rules] {
        if let Ok((t, _)) = status::read_note(p) {
            s.push_str(&format!(
                "\n\n===== {} =====\n\n{}\n",
                p.display(),
                t.trim()
            ));
        }
    }
    s.push_str("\n\n===== Where everything stands =====\n\n");
    s.push_str(overview_md(world).trim());
    s.push('\n');
    s
}

/// Longest hand-off note copied into a start prompt.
const PROMPT_NOTE_CHARS: usize = 6000;

/// News that belongs to one project (matched by name, not case sensitive).
pub fn news_for<'a>(news: &'a [FeedItem], name: &str) -> Vec<&'a FeedItem> {
    let n = name.trim().to_lowercase();
    news.iter()
        .filter(|i| i.project.trim().to_lowercase() == n)
        .collect()
}

/// Projects in the order the list shows them: by state group (being worked on counts as
/// Active and goes first), then as written.
pub fn ordered(world: &World) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..world.projects.len()).collect();
    idx.sort_by_key(|&i| {
        let p = &world.projects[i];
        (p.slot().sort_rank(), !p.is_working())
    });
    idx
}

// ---------------------------------------------------------------------------
// Snapshot for other tools.

#[derive(Serialize)]
struct SnapProject<'a> {
    name: &'a str,
    what: &'a str,
    state: State,
    waiting_on: &'a str,
    folder: String,
    folder_found: bool,
    app: String,
    status_file: String,
    status_found: bool,
    status_updated: String,
    handoff_file: String,
    last_worked_by: &'a str,
    last_worked_when: &'a str,
    doing: &'a str,
    working_now: &'a str,
    being_worked_on: bool,
    step_now: &'a str,
    open_questions: &'a [String],
    handoff_may_be_out_of_date: bool,
    next: &'a [String],
    next_source: NextSource,
    summary: &'a [String],
    checked_off: usize,
    still_open: usize,
}

#[derive(Serialize)]
struct Snapshot<'a> {
    about: &'static str,
    focus: Option<&'a str>,
    projects: Vec<SnapProject<'a>>,
}

fn path_text(p: &Option<PathBuf>) -> String {
    p.as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

pub fn fmt_time(t: Option<SystemTime>) -> String {
    t.map(|t| {
        chrono::DateTime::<chrono::Local>::from(t)
            .format("%Y-%m-%d %H:%M")
            .to_string()
    })
    .unwrap_or_default()
}

/// Build the snapshot text. Holds no clock time of its own, so an unchanged world gives
/// the same text and the file is not rewritten.
pub fn snapshot_json(world: &World, focus: Option<&str>) -> String {
    let snap = Snapshot {
        about: "Written by Home Base. Every project, where it is and what's next. Read-only copy; edit projects.toml instead.",
        focus,
        projects: world
            .projects
            .iter()
            .map(|p| SnapProject {
                name: &p.cfg.name,
                what: &p.cfg.what,
                state: p.cfg.state,
                waiting_on: &p.cfg.waiting_on,
                folder: path_text(&p.folder.path),
                folder_found: p.folder.found,
                app: path_text(&p.app.path),
                status_file: path_text(&p.status_path),
                status_found: p.status_found,
                status_updated: fmt_time(p.status_modified),
                handoff_file: path_text(&p.handoff_path),
                last_worked_by: &p.handoff.last_worked_by,
                last_worked_when: &p.handoff.when,
                doing: &p.handoff.doing,
                working_now: &p.handoff.working_now,
                being_worked_on: p.is_working(),
                step_now: &p.handoff.step_now,
                open_questions: &p.handoff.open_questions,
                handoff_may_be_out_of_date: p.handoff_stale,
                next: &p.next,
                next_source: p.next_source,
                summary: &p.status.summary,
                checked_off: p.status.done,
                still_open: p.status.open,
            })
            .collect(),
    };
    serde_json::to_string_pretty(&snap).unwrap_or_default()
}

/// Write `homebase-snapshot.json` next to the app when its content changed.
/// Writes a temp file first, then swaps it in, so a reader never sees half a file.
pub fn write_snapshot(base: &Path, text: &str) -> std::io::Result<bool> {
    let path = base.join("homebase-snapshot.json");
    if std::fs::read_to_string(&path).ok().as_deref() == Some(text) {
        return Ok(false);
    }
    crate::fsutil::write_atomic(&path, text)?;
    Ok(true)
}

/// The note every AI can read: the same facts as the snapshot, in plain words.
pub const OVERVIEW_FILE: &str = "00 WHERE EVERYTHING STANDS.md";

/// Build the note. No clock time of its own, like the snapshot.
pub fn overview_md(world: &World) -> String {
    let mut s = String::from(
        "# Where everything stands (every project)\n\nWritten by Home Base from each project's hand-off note, status note and projects.toml. Don't edit this file: change the hand-off note instead (`homebase.exe start` and `finish`).\n",
    );
    for i in ordered(world) {
        let p = &world.projects[i];
        let h = &p.handoff;
        s.push_str(&format!("\n## {} ({})\n\n", p.cfg.name, p.state_text()));
        let mut line = |k: &str, v: &str| {
            if !v.trim().is_empty() {
                s.push_str(&format!("- {k}: {}\n", v.trim()));
            }
        };
        line("What it is", &p.cfg.what);
        if p.forgot_check_out() {
            line(
                "Checked in and went quiet",
                &format!(
                    "{} (it may have stopped without checking out)",
                    h.working_now
                ),
            );
        } else {
            line("Working on it now", &h.working_now);
            if p.is_working() {
                line("Step it is on", &h.step_now);
            }
        }
        let who = [h.last_worked_by.as_str(), h.when.as_str()]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        line("Last worked on by", &who);
        line("Doing", &h.doing);
        line("Last step finished", &h.last_step);
        line("Next step", p.first_next().unwrap_or("none written"));
        line("Waiting on", &p.cfg.waiting_on);
        for q in &h.open_questions {
            line("Open question for the user", q);
        }
        line("Don't", &h.dont);
        if p.handoff_stale {
            line(
                "Warning",
                "files changed after the hand-off note was written, so it may be out of date",
            );
        }
        line("Folder", &path_text(&p.folder.path));
        line("Hand-off note", &path_text(&p.handoff_path));
        line("Status note", &path_text(&p.status_path));
    }
    s
}

/// Write both copies (JSON for tools, a note for the AIs) when their content changed.
pub fn write_snapshots(base: &Path, world: &World, json: &str) -> std::io::Result<bool> {
    let a = write_snapshot(base, json)?;
    let note = overview_md(world);
    let path = base.join(OVERVIEW_FILE);
    if std::fs::read_to_string(&path).ok().as_deref() == Some(note.as_str()) {
        return Ok(a);
    }
    crate::fsutil::write_atomic(&path, &note)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_base(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hb-model-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn first_run_writes_list_and_loads() {
        let base = temp_base("first");
        let w = load_world(&base, None, true);
        assert!(w.first_run);
        assert!(base.join("projects.toml").exists());
        assert!(w.list_error.is_none());
        assert!(w.projects.is_empty());
        for (name, _) in crate::defaults::STARTER_NOTES {
            assert!(base.join(name).exists(), "{name}");
        }
        // Works on any PC, the user's included: "found" says what is really on the disk.
        for p in &w.projects {
            let there = p.folder.path.as_deref().is_some_and(Path::exists);
            assert_eq!(p.folder.found, there, "{}", p.cfg.name);
        }
        let again = load_world(&base, None, true);
        assert!(!again.first_run);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn status_note_beats_hand_written_next_and_bad_list_keeps_last_good() {
        let base = temp_base("status");
        let proj = base.join("Proj");
        std::fs::create_dir_all(proj.join("00 Overview")).unwrap();
        std::fs::write(
            proj.join("00 Overview/STATUS.md"),
            "# Status\n## Where it stands\n- Half done\n## Next\n- Write the tests\n",
        )
        .unwrap();
        std::fs::write(
            base.join("projects.toml"),
            "[[project]]\nname='P'\nfolder='Proj'\nnext='hand written'\n[[project]]\nname='Q'\nnext='only hand'\n",
        )
        .unwrap();
        let w = load_world(&base, None, true);
        let p = &w.projects[0];
        assert!(p.folder.found && p.status_found);
        assert_eq!(p.next, vec!["Write the tests"]);
        assert_eq!(p.next_source, NextSource::StatusNote);
        assert_eq!(p.status.summary, vec!["Half done"]);
        assert_eq!(w.projects[1].next, vec!["only hand"]);
        assert_eq!(w.projects[1].next_source, NextSource::ProjectList);

        // Break the file: the error shows and the last good list stays.
        let good = ProjectList::load(&base.join("projects.toml")).unwrap();
        std::fs::write(base.join("projects.toml"), "[[project]\nname=").unwrap();
        let w2 = load_world(&base, Some(&good), false);
        assert!(w2.list_error.is_some());
        assert_eq!(w2.projects.len(), 2);

        // Snapshot is only rewritten when it changes.
        let s = snapshot_json(&w, Some("P"));
        assert!(write_snapshot(&base, &s).unwrap());
        assert!(!write_snapshot(&base, &s).unwrap());
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["projects"][0]["next"][0], "Write the tests");
        assert_eq!(v["focus"], "P");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn handoff_next_step_comes_first_and_prompt_names_files() {
        let base = temp_base("handoff");
        let notes = base.join("Hub/Projects/P");
        let code = base.join("Code");
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::create_dir_all(&code).unwrap();
        std::fs::write(
            notes.join("HANDOFF.md"),
            "# HANDOFF: P\nLast worked by: ChatGPT\nWhen: 2026-12-21 10:00\nNext step: wire the namer\nOpen questions:\n- keep old?\n",
        )
        .unwrap();
        std::fs::write(
            notes.join("STATUS.md"),
            "# s\n## Next\n- write tests\n- wire the namer\n",
        )
        .unwrap();
        std::fs::write(
            base.join("projects.toml"),
            "[settings]\nhub='Hub'\n[[project]]\nname='P'\nfolder='Code'\nnotes_folder='Hub/Projects/P'\n",
        )
        .unwrap();
        let w = load_world(&base, None, true);
        let p = &w.projects[0];
        assert!(p.handoff_found && p.status_found);
        assert_eq!(p.next, vec!["wire the namer", "write tests"]);
        assert_eq!(p.next_source, NextSource::Handoff);
        assert_eq!(p.handoff.last_worked_by, "ChatGPT");
        assert!(!p.handoff_stale);
        let prompt = start_prompt(&w, p);
        assert!(prompt.contains("00 START HERE.md"));
        assert!(prompt.contains("HANDOFF.md"));
        assert!(prompt.contains("wire the namer"));
        assert!(prompt.contains("here is the hand-off note"));
        assert!(prompt.contains("Last worked by: ChatGPT"));
        let snap = snapshot_json(&w, None);
        assert!(snap.contains("\"last_worked_by\": \"ChatGPT\""));

        // A code file changed well after the note: flagged as out of date.
        let f = std::fs::File::create(code.join("main.rs")).unwrap();
        f.set_modified(SystemTime::now() + std::time::Duration::from_secs(7200))
            .unwrap();
        let w = load_world(&base, None, true);
        assert!(w.projects[0].handoff_stale);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn shared_and_finished_status_notes_do_not_leak_steps() {
        let base = temp_base("shared");
        for p in ["A", "B", "C"] {
            std::fs::create_dir_all(base.join(p)).unwrap();
        }
        std::fs::write(base.join("S.md"), "# s\n## Next\n- fix the HUD of A\n").unwrap();
        std::fs::write(base.join("C/STATUS.md"), "# s\n- [ ] old open box\n").unwrap();
        std::fs::write(base.join("B/HANDOFF.md"), "Next step: wait for the user\n").unwrap();
        std::fs::write(
            base.join("C/HANDOFF.md"),
            format!(
                "Working now: ChatGPT\nNext step: {}END\n",
                "long ".repeat(200)
            ),
        )
        .unwrap();
        std::fs::write(
            base.join("C/HANDOFF-HISTORY.md"),
            "- 2026-12-21 10:00 · ChatGPT · did it; next: go\n",
        )
        .unwrap();
        std::fs::write(
            base.join("projects.toml"),
            "[settings]\nhub='.'\n[[project]]\nname='A'\nfolder='A'\nstatus_file='S.md'\n[[project]]\nname='B'\nfolder='B'\nstatus_file='S.md'\n[[project]]\nname='C'\nfolder='C'\napp='gone.exe'\nstate='done'\n",
        )
        .unwrap();
        let w = load_world(&base, None, false);
        let [a, b, c] = &w.projects[..] else { panic!() };
        // Nothing else says what A does next, so the shared note still counts there.
        assert_eq!(a.next, vec!["fix the HUD of A"]);
        assert_eq!(b.next, vec!["wait for the user"]);
        assert!(b.status_shared && !c.status_shared);
        assert_eq!(c.next.len(), 1);
        assert!(c.next[0].ends_with("END"), "a long next step is never cut");
        assert!(overview_md(&w).contains("END"));
        assert_eq!(w.activity.len(), 1);
        assert_eq!(c.missing_places().len(), 1);
        assert!(c.check_in_age().is_some() && b.check_in_age().is_none());
        assert!(catch_up_prompt(&w, false).contains("homebase.exe"));
        assert!(catch_up_prompt(&w, true).contains("wait for the user"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn worked_on_means_active_until_it_goes_quiet() {
        let base = temp_base("working");
        for p in ["A", "P"] {
            std::fs::create_dir_all(base.join(p)).unwrap();
        }
        let note = base.join("P/HANDOFF.md");
        std::fs::write(
            &note,
            "Working now: ChatGPT\nStep now: paint the cat\nNext step: x\n",
        )
        .unwrap();
        std::fs::write(
            base.join("projects.toml"),
            "[[project]]\nname='A'\nfolder='A'\n[[project]]\nname='P'\nfolder='P'\nstate='paused'\n",
        )
        .unwrap();
        let mut cache = Cache::default();
        let w = load_world_with(&base, None, false, &mut cache);
        let p = &w.projects[1];
        assert_eq!((p.slot(), p.cfg.state), (State::Active, State::Paused));
        assert_eq!(p.step(), "paint the cat");
        assert_eq!(
            ordered(&w),
            vec![1, 0],
            "the one being worked on comes first"
        );
        assert!(overview_md(&w).contains("## P (Active now, own state Paused)"));

        // Quiet for longer than the limit: its own state again, and it says so.
        let old = SystemTime::now() - Duration::from_secs(LONG_CHECK_IN_SECS + 60);
        let f = std::fs::File::options().write(true).open(&note).unwrap();
        f.set_modified(old).unwrap();
        drop(f);
        let w = load_world_with(&base, None, false, &mut cache);
        let p = &w.projects[1];
        assert!(p.forgot_check_out() && p.slot() == State::Paused);
        assert!(overview_md(&w).contains("went quiet"));

        // A changed note is seen at once, although the rest is remembered.
        std::fs::write(&note, "Working now: nobody\nNext step: y\n").unwrap();
        let w = load_world_with(&base, None, false, &mut cache);
        assert_eq!(w.projects[1].next, vec!["y"]);
        assert!(!w.projects[1].forgot_check_out());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn order_groups_by_state() {
        let base = temp_base("order");
        std::fs::write(
            base.join("projects.toml"),
            "[[project]]\nname='D'\nstate='done'\n[[project]]\nname='A'\n[[project]]\nname='P'\nstate='paused'\n[[project]]\nname='A2'\n",
        )
        .unwrap();
        let w = load_world(&base, None, true);
        let names: Vec<&str> = ordered(&w)
            .iter()
            .map(|&i| w.projects[i].cfg.name.as_str())
            .collect();
        assert_eq!(names, vec!["A", "A2", "P", "D"]);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
