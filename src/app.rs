//! The window.
//!
//! Layout, top to bottom: a header with the date and a few buttons, a big "Today's
//! focus" card that says what to do next, and below it the project list (left) and the
//! chosen project's details (right).

mod guide;
mod learn;
mod pages;

use self::pages::{AddBox, Page, PasteBox, dot};
use crate::activity::{self, Family};
use crate::config::{ProjectList, State};
use crate::model::{self, NextSource, Place, ProjectView, World};
use crate::state::{LoadOutcome, UiState, WindowPlace};
use crate::theme::{self, pal};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Margin, RichText, Sense, Shadow, Stroke,
    TextStyle, Vec2,
};
use home_base::update;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

fn state_color(s: State) -> Color32 {
    match s {
        State::Active => pal().active,
        State::Waiting => pal().waiting,
        State::Paused => pal().paused,
        State::Idea => pal().idea,
        State::Done => pal().done,
    }
}

/// Something a click asked for, done after the frame is drawn.
enum Action {
    Open(PathBuf),
    EditList,
    Select(String),
    SetFocus(Option<String>),
    Refresh,
    CopyPrompt(String),
    /// True: with the notes themselves in it.
    CopyCatchUp(bool),
    /// Open a project on the Projects page.
    ShowProject(String),
    SetState(String, State),
    PasteUpdate(String),
    AddProject,
    /// Add a project that starts with this kind's notes and folders.
    AddKind(home_base::learn::Kind),
    CopyText(String),
    OpenLearn,
    SetTheme(&'static str),
    ShowGuide,
    AddSample,
    /// AGENTS.md and CLAUDE.md for this project's folder.
    MakeRules(String),
    /// A report about a problem, for an AI.
    CopyReport(String),
    /// Zip a project's folder and notes.
    Backup(String),
}

/// How often the one overview file is checked for a change by the check-in tool.
const WATCH_EVERY: Duration = Duration::from_secs(2);
/// Added to the time between looks while the window is minimized.
const MINIMIZED_EXTRA: Duration = Duration::from_secs(270);

pub struct HomeBase {
    base: PathBuf,
    world: World,
    last_good: Option<ProjectList>,
    state: UiState,
    loader: Option<Receiver<World>>,
    next_refresh: Instant,
    was_focused: bool,
    notes_dirty_since: Option<Instant>,
    message: Option<(String, bool, Instant)>,
    last_snapshot: String,
    /// False when the state file couldn't be read, so it is never overwritten.
    can_save: bool,
    /// False when the app's folder is read-only.
    folder_writable: bool,
    loader_started: Option<Instant>,
    /// The first load (which may write the starting list) has been started.
    first_load_started: bool,
    page: Page,
    page_since: Instant,
    /// Whose work the Activity page shows. None: everyone's.
    activity_of: Option<Family>,
    /// What is typed in the search box above the list.
    search: String,
    paste: Option<PasteBox>,
    add: Option<AddBox>,
    learn: learn::Learn,
    /// The card of the quick tour that is open.
    guide: Option<usize>,
    spots: guide::Spots,
    /// The last error shown, for the report.
    last_error: Option<String>,
    /// When the overview file was last seen changing, and when to look at it again. The
    /// check-in tool rewrites it, so the window can show a check-in within two seconds.
    overview_seen: Option<SystemTime>,
    overview_next: Instant,
    /// A change being written to the notes.
    job: Option<Receiver<Result<String, String>>>,
    /// Notes changed while a load was running, so that load is already old.
    refresh_again: bool,
    /// What the last look found, so unchanged notes and folders aren't read again.
    cache: Arc<Mutex<model::Cache>>,
    /// Off when Windows is set to show no animations.
    animate: bool,
    /// The project whose details fade in.
    shown_since: (Option<String>, Instant),
}

impl HomeBase {
    pub fn new(cc: &eframe::CreationContext<'_>, base: PathBuf) -> Self {
        let (state, outcome) = UiState::load(&base);
        theme::set(state.theme.as_deref().unwrap_or_default());
        apply_style(&cc.egui_ctx);
        let page = Page::from_label(state.page.as_deref());
        let folder_writable = crate::fsutil::folder_is_writable(&base);
        // The window opens at once; the first look at every project runs in the
        // background (a slow drive never keeps the window from showing).
        let mut app = Self {
            base,
            last_good: None,
            world: World::default(),
            state,
            loader: None,
            next_refresh: Instant::now(),
            was_focused: true,
            notes_dirty_since: None,
            message: None,
            last_snapshot: String::new(),
            can_save: !matches!(outcome, LoadOutcome::Unreadable(_)),
            folder_writable,
            loader_started: None,
            first_load_started: false,
            page,
            page_since: Instant::now(),
            activity_of: None,
            search: String::new(),
            paste: None,
            add: None,
            learn: learn::Learn::default(),
            guide: None,
            spots: guide::Spots::default(),
            last_error: None,
            overview_seen: None,
            overview_next: Instant::now(),
            job: None,
            refresh_again: false,
            cache: Arc::default(),
            animate: crate::launch::animations_on(),
            shown_since: (None, Instant::now()),
        };
        match outcome {
            LoadOutcome::SetAside(p) => app.say(
                format!(
                    "Your saved notes file was damaged, so it was put aside as {} and a fresh one started.",
                    p.file_name().unwrap_or_default().to_string_lossy()
                ),
                true,
            ),
            LoadOutcome::Unreadable(e) => app.say(
                format!("Couldn't read your saved notes ({e}). Notes typed now won't be saved, so the old file stays safe. Close and reopen Home Base to try again."),
                true,
            ),
            LoadOutcome::Fine | LoadOutcome::NoFile => {}
        }
        app.start_refresh(&cc.egui_ctx);
        app
    }

    fn refresh_every(&self) -> Duration {
        Duration::from_secs(self.world.settings.refresh_seconds.clamp(10, 86_400))
    }

    /// Load everything again on a background thread.
    fn start_refresh(&mut self, ctx: &egui::Context) {
        if self.loader.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let base = self.base.clone();
        let last_good = self.last_good.clone();
        let ctx = ctx.clone();
        let cache = self.cache.clone();
        // Only the first load of a run may write the starting list.
        let may_create = !self.first_load_started && self.folder_writable;
        self.first_load_started = true;
        let spawned = std::thread::Builder::new()
            .name("home-base-refresh".into())
            .spawn(move || {
                let w = {
                    let mut c = cache.lock().unwrap_or_else(PoisonError::into_inner);
                    model::load_world_with(&base, last_good.as_ref(), may_create, &mut c)
                };
                let _ = tx.send(w);
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.loader = Some(rx);
            self.loader_started = Some(Instant::now());
        }
        self.next_refresh = Instant::now() + self.refresh_every();
    }

    /// Did the check-in tool write something since the last look? One small check.
    fn overview_changed(&mut self) -> bool {
        if Instant::now() < self.overview_next {
            return false;
        }
        self.overview_next = Instant::now() + WATCH_EVERY;
        let now = std::fs::metadata(self.base.join("homebase-snapshot.json"))
            .and_then(|m| m.modified())
            .ok();
        let changed = now.is_some() && now != self.overview_seen;
        self.overview_seen = now;
        changed
    }

    /// Refresh by hand: look at everything, also what hasn't changed.
    fn look_at_everything(&mut self, ctx: &egui::Context) {
        if let Ok(mut c) = self.cache.try_lock() {
            c.forget();
        }
        self.start_refresh(ctx);
    }

    /// How long a small movement takes (0 when animations are off in Windows).
    fn anim(&self, secs: f32) -> f32 {
        if self.animate { secs } else { 0.0 }
    }

    /// 0 to 1 over a short moment, for fading something in.
    fn fade(&self, ctx: &egui::Context, since: Instant) -> f32 {
        let t = since.elapsed().as_secs_f32() / 0.16;
        if !self.animate || t >= 1.0 {
            return 1.0;
        }
        ctx.request_repaint();
        0.25 + 0.75 * t
    }

    /// Remember where the window is, so it opens there next time.
    fn note_window(&mut self, ctx: &egui::Context) {
        let (outer, inner, max, min, scale) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.outer_rect,
                v.inner_rect,
                v.maximized.unwrap_or(false),
                v.minimized.unwrap_or(false),
                v.native_pixels_per_point.unwrap_or(1.0),
            )
        });
        let (Some(o), Some(i)) = (outer, inner) else {
            return;
        };
        if min {
            return;
        }
        if max {
            // Keep the size it goes back to.
            if let Some(w) = &mut self.state.window {
                w.maximized = true;
            }
            return;
        }
        let place = WindowPlace {
            x: o.min.x,
            y: o.min.y,
            w: i.width(),
            h: i.height(),
            maximized: false,
            scale,
        };
        if place.is_sane() {
            self.state.window = Some(place);
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.paste.is_some() || self.add.is_some() || self.guide_open() {
            return;
        }
        use egui::{Key, Modifiers};
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            self.open_help();
        }
        let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
        for (key, page) in keys.into_iter().zip(Page::ALL) {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
                self.go_to(page);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.go_to(Page::Projects);
            ctx.memory_mut(|m| m.request_focus(search_id()));
        }
        // Up and Down walk through the list, unless something is being typed.
        if self.page != Page::Projects || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let step = ctx.input(|i| {
            i32::from(i.key_pressed(Key::ArrowDown)) - i32::from(i.key_pressed(Key::ArrowUp))
        });
        if step != 0 {
            let list = self.visible_projects();
            let at = list
                .iter()
                .position(|n| self.state.selected.as_ref() == Some(n));
            let to = match at {
                Some(i) => (i as i32 + step).clamp(0, list.len() as i32 - 1) as usize,
                None => 0,
            };
            if let Some(n) = list.get(to) {
                self.state.selected = Some(n.clone());
            }
        }
    }

    /// Is this project in the list now (search text, and the Done and Idea groups)?
    fn is_visible(&self, p: &ProjectView) -> bool {
        let q = self.search.trim().to_lowercase();
        if q.is_empty() {
            return self.state.show_done || !matches!(p.slot(), State::Idea | State::Done);
        }
        // Searching looks through finished projects too.
        let hay = format!(
            "{} {} {} {} {} {} {}",
            p.cfg.name,
            p.cfg.what,
            p.handoff.doing,
            p.next.join(" "),
            p.handoff.last_worked_by,
            p.handoff.working_now,
            p.handoff.step_now
        )
        .to_lowercase();
        q.split_whitespace().all(|w| hay.contains(w))
    }

    fn visible_projects(&self) -> Vec<String> {
        model::ordered(&self.world)
            .into_iter()
            .map(|i| &self.world.projects[i])
            .filter(|p| self.is_visible(p))
            .map(|p| p.cfg.name.clone())
            .collect()
    }

    fn poll_loader(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.loader else { return };
        match rx.try_recv() {
            Ok(world) => {
                self.loader = None;
                self.loader_started = None;
                if world.good_list.is_some() {
                    self.last_good = world.good_list.clone();
                }
                if self.refresh_again {
                    // It read the notes before the last change; look once more.
                    self.refresh_again = false;
                    self.start_refresh(ctx);
                    return;
                }
                let news = pages::changes(&self.world, &world);
                self.world = world;
                self.after_load();
                self.say_news(news);
                // The first time, with nothing in the list yet.
                if !self.state.guide_seen
                    && self.world.projects.is_empty()
                    && self.world.list_error.is_none()
                    && self.guide.is_none()
                {
                    self.guide = Some(0);
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.loader = None;
                self.loader_started = None;
            }
        }
    }

    /// Keep the selection and focus pointing at real projects, then update the snapshot.
    fn after_load(&mut self) {
        // Today's focus is never cleared here: a list that is half-saved or has a typo
        // must not wipe it. The focus card simply waits until the name shows up again.
        let names: Vec<&str> = self
            .world
            .projects
            .iter()
            .map(|p| p.cfg.name.as_str())
            .collect();
        let has = |n: &Option<String>| n.as_deref().is_some_and(|n| names.contains(&n));
        let selected_ok = has(&self.state.selected);
        if !selected_ok && self.world.list_error.is_none() && !self.world.projects.is_empty() {
            self.state.selected = self
                .state
                .focus
                .clone()
                .or_else(|| {
                    self.world
                        .projects
                        .iter()
                        .find(|p| p.slot() == State::Active)
                        .map(|p| p.cfg.name.clone())
                })
                .or_else(|| self.world.projects.first().map(|p| p.cfg.name.clone()));
        }
        self.write_snapshot();
    }

    fn write_snapshot(&mut self) {
        if !self.world.settings.write_snapshot || self.world.list_error.is_some() {
            return;
        }
        let text = model::snapshot_json(&self.world, self.state.focus.as_deref());
        if text == self.last_snapshot {
            return;
        }
        // A failed write (another program has the file open) is tried again on the
        // next refresh, so it isn't worth a warning.
        if model::write_snapshots(&self.base, &self.world, &text).is_ok() {
            self.last_snapshot = text;
        }
    }

    fn save_state(&mut self) {
        if !self.can_save || !self.folder_writable {
            self.notes_dirty_since = None;
            return;
        }
        if let Err(e) = self.state.save(&self.base) {
            self.say(format!("Could not save your notes and focus: {e}"), true);
        }
        self.notes_dirty_since = None;
    }

    fn say(&mut self, text: String, is_error: bool) {
        if is_error {
            self.last_error = Some(text.clone());
        }
        self.message = Some((text, is_error, Instant::now()));
    }

    /// Tell the user what the AIs did since the last look, without hiding a message still shown.
    fn say_news(&mut self, news: Vec<String>) {
        if news.is_empty() {
            return;
        }
        let extra = news.len().saturating_sub(3);
        let mut text = news.into_iter().take(3).collect::<Vec<_>>().join("\n");
        if extra > 0 {
            text.push_str(&format!("\nand {extra} more, see Activity"));
        }
        let mut is_error = false;
        if let Some((old, e, _)) = &self.message {
            text = format!("{old}\n{text}");
            is_error = *e;
        }
        self.say(text, is_error);
    }

    fn project(&self, name: &str) -> Option<&ProjectView> {
        self.world.projects.iter().find(|p| p.cfg.name == name)
    }

    fn run(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Open(p) => {
                if let Err(e) = crate::launch::open(&p) {
                    self.say(e, true);
                }
            }
            Action::EditList => {
                let p = model::projects_file(&self.base);
                match crate::launch::open_in_notepad(&p) {
                    Ok(()) => self.say(
                        "Opened projects.toml in Notepad. Save it and Home Base picks up the change by itself.".into(),
                        false,
                    ),
                    Err(e) => self.say(e, true),
                }
            }
            Action::Select(n) => {
                self.state.selected = Some(n);
                self.save_state();
            }
            Action::SetFocus(n) => {
                if let Some(n) = &n {
                    self.state.selected = Some(n.clone());
                }
                self.state.focus = n;
                self.save_state();
                self.write_snapshot();
            }
            Action::CopyPrompt(name) => {
                if let Some(p) = self.project(&name) {
                    let text = model::start_prompt(&self.world, p);
                    ctx.copy_text(text);
                    self.say(
                        format!("Copied the start prompt for {name}. Paste it into Claude or ChatGPT to pick up where you left off."),
                        false,
                    );
                }
            }
            Action::CopyCatchUp(whole) => {
                ctx.copy_text(model::catch_up_prompt(&self.world, whole));
                let what = if whole {
                    "Copied the catch-up. Paste it into the chat."
                } else {
                    "Copied the start text. Paste it into Claude Code or Codex."
                };
                self.say(what.into(), false);
            }
            Action::ShowProject(n) => {
                if self
                    .project(&n)
                    .is_some_and(|p| matches!(p.slot(), State::Done | State::Idea))
                {
                    self.state.show_done = true;
                }
                self.search.clear();
                self.state.selected = Some(n);
                self.go_to(Page::Projects);
                self.save_state();
            }
            Action::SetState(n, to) => {
                if to == State::Done {
                    self.state.show_done = true;
                }
                self.in_background(ctx, move |base| update::set_state(base, &n, to));
            }
            Action::AddProject => self.add = Some(AddBox::default()),
            Action::AddKind(k) => self.add = Some(AddBox::of(k)),
            Action::OpenLearn => self.go_to(Page::Learn),
            Action::CopyText(t) => {
                ctx.copy_text(t);
                self.say(
                    "Copied. Paste it into your AI and fill in the parts between [ ].".into(),
                    false,
                );
            }
            Action::PasteUpdate(n) => self.paste = Some(PasteBox::new(n)),
            Action::ShowGuide => {
                self.go_to(Page::Projects);
                self.guide = Some(0);
            }
            Action::AddSample => {
                let name = home_base::learn::SAMPLE_NAME;
                if self.project(name).is_none()
                    && let Err(e) = update::add_sample(&self.base)
                {
                    self.say(e, true);
                    return;
                }
                self.search.clear();
                self.state.selected = Some(name.to_owned());
                self.go_to(Page::Projects);
                self.say(
                    "This is the sample. Press Read hand-off, or open its notes folder under Places.".into(),
                    false,
                );
                self.refresh_again = self.loader.is_some();
                self.start_refresh(ctx);
            }
            Action::MakeRules(n) => {
                let Some(p) = self.project(&n) else { return };
                let (Some(f), Some(notes)) = (p.folder.path.clone(), p.notes_folder.path.clone())
                else {
                    self.say(
                        format!("{n} needs a project folder and a notes folder first."),
                        true,
                    );
                    return;
                };
                match home_base::learn::make_rules(&n, &notes, &f) {
                    Ok(()) => self.say(format!("The rules files are in the folder of {n}."), false),
                    Err(e) => self.say(format!("Can't write the rules files: {e}"), true),
                }
            }
            Action::CopyReport(what) => {
                ctx.copy_text(self.problem_report(&what));
                self.say(
                    "Copied the report, without your name and folders. Paste it into your AI."
                        .into(),
                    false,
                );
            }
            Action::Backup(n) => {
                let Some(p) = self.project(&n) else { return };
                let (f, notes) = (p.folder.path.clone(), p.notes_folder.path.clone());
                self.say(format!("Backing up {n}…"), false);
                self.in_background(ctx, move |base| {
                    home_base::backup::project(base, &n, f.as_deref(), notes.as_deref())
                        .map(|d| format!("Backed up {n} in {}", d.display()))
                });
            }
            Action::SetTheme(name) => {
                theme::set(name);
                apply_colors(ctx);
                self.state.theme = Some(name.to_owned());
                self.save_state();
            }
            Action::Refresh => {
                self.look_at_everything(ctx);
                self.say("Looking at every project again.".into(), false);
            }
        }
    }
}

impl eframe::App for HomeBase {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_loader(&ctx);
        self.poll_job(&ctx);
        self.note_window(&ctx);
        self.shortcuts(&ctx);

        // Look again on a timer, when the window comes back to the front, or on F5.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let f5 = ctx.input(|i| i.key_pressed(egui::Key::F5));
        if self.loader.is_none() {
            // Out of sight, looking now and then is enough.
            let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
            let due = if minimized {
                self.next_refresh + MINIMIZED_EXTRA
            } else {
                self.next_refresh
            };
            if !minimized && self.overview_changed() {
                self.start_refresh(&ctx);
            } else if f5 {
                self.look_at_everything(&ctx);
            } else if Instant::now() >= due || (focused && !self.was_focused) {
                self.start_refresh(&ctx);
            }
            // While a load runs, its thread wakes the window when it's done, so no
            // timer is set then (that would redraw nonstop on a slow drive).
            let due = if minimized {
                self.next_refresh + MINIMIZED_EXTRA
            } else {
                self.next_refresh
            };
            ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
            if !minimized {
                ctx.request_repaint_after(WATCH_EVERY);
            }
        } else if let Some(started) = self.loader_started {
            // Wake once to say "still looking" if a drive is slow.
            let note_at = Duration::from_secs(20);
            let el = started.elapsed();
            if el < note_at {
                ctx.request_repaint_after(note_at - el);
            }
        }
        self.was_focused = focused;

        // Save notes a moment after typing stops.
        if let Some(t) = self.notes_dirty_since {
            let wait = Duration::from_millis(1200);
            let el = t.elapsed();
            if el >= wait {
                self.save_state();
            } else {
                ctx.request_repaint_after(wait - el);
            }
        }
        if let Some((_, _, at)) = &self.message {
            // Longer while the user is in another window, so he can still see it.
            let show_for = Duration::from_secs(if focused { 8 } else { 30 });
            let el = at.elapsed();
            if el >= show_for {
                self.message = None;
            } else {
                ctx.request_repaint_after(show_for - el);
            }
        }

        paint_background(ui);
        let mut actions: Vec<Action> = Vec::new();

        egui::Panel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                self.header(ui, &mut actions);
                ui.add_space(8.0);
                self.tab_bar(ui);
                ui.add_space(8.0);
                self.now_strip(ui, &mut actions);
            });

        if let Some((text, is_error, _)) = &self.message {
            let (fill, color) = if *is_error {
                (pal().warn_bg, pal().warn_text)
            } else {
                (pal().info_bg, pal().text)
            };
            let text = text.clone();
            egui::Panel::bottom("message")
                .frame(
                    egui::Frame::new()
                        .fill(fill)
                        .inner_margin(Margin::symmetric(20, 10)),
                )
                .show_separator_line(false)
                .show(ui, |ui| {
                    ui.label(RichText::new(text).color(color));
                });
        }

        if self.page == Page::Projects {
            egui::Panel::left("list")
                .resizable(true)
                .default_size(330.0)
                .size_range(260.0..=520.0)
                .frame(
                    egui::Frame::new()
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(Margin {
                            left: 16,
                            right: 8,
                            top: 4,
                            bottom: 16,
                        }),
                )
                .show_separator_line(false)
                .show(ui, |ui| self.project_list(ui, &mut actions));
        }
        if self.page == Page::Learn {
            egui::Panel::left("lessons")
                .resizable(true)
                .default_size(280.0)
                .size_range(220.0..=420.0)
                .frame(
                    egui::Frame::new()
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(Margin {
                            left: 16,
                            right: 8,
                            top: 4,
                            bottom: 16,
                        }),
                )
                .show_separator_line(false)
                .show(ui, |ui| self.lesson_list(ui));
        }

        egui::CentralPanel::no_frame()
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin {
                        left: 8,
                        right: 20,
                        top: 4,
                        bottom: 16,
                    }),
            )
            .show(ui, |ui| {
                let fade = self.fade(&ctx, self.page_since);
                ui.set_opacity(fade);
                egui::ScrollArea::vertical()
                    .id_salt(("page", self.page.label(), self.lesson_at()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(Margin {
                                left: if self.page == Page::Projects { 0 } else { 12 },
                                right: 14,
                                top: 0,
                                bottom: 0,
                            })
                            .show(ui, |ui| match self.page {
                                Page::Projects => self.central(ui, &mut actions),
                                Page::ForYou => self.for_you_page(ui, &mut actions),
                                Page::Activity => self.activity_page(ui, &mut actions),
                                Page::Ais => self.ais_page(ui, &mut actions),
                                Page::Learn => self.learn_page(ui, &mut actions),
                            });
                    });
            });
        self.paste_window(&ctx);
        self.add_window(&ctx);
        self.guide_window(&ctx);
        for a in actions {
            self.run(a, &ctx);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.can_save && self.folder_writable {
            let _ = self.state.save(&self.base);
        }
    }
}

// ---------------------------------------------------------------------------
// Pieces of the window.

impl HomeBase {
    fn central(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        self.banners(ui, actions);
        if self.world.loaded_at.is_some()
            && self.world.projects.is_empty()
            && self.world.list_error.is_none()
        {
            welcome(ui, actions);
            return;
        }
        self.hero(ui, actions);
        ui.add_space(14.0);
        self.details(ui, actions);
        self.general_news(ui);
    }

    fn header(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(bold("Home Base", 24.0).color(pal().text))
                    .on_hover_text(concat!("Version ", env!("CARGO_PKG_VERSION")));
                let today = chrono::Local::now().format("%A, %B %-d").to_string();
                let updated = self
                    .world
                    .loaded_at
                    .map(|t| {
                        chrono::DateTime::<chrono::Local>::from(t)
                            .format("%-I:%M %p")
                            .to_string()
                    })
                    .unwrap_or_default();
                let looking = match self.loader_started {
                    Some(t) if t.elapsed() >= Duration::from_secs(20) => {
                        "  ·  still looking (a drive may be slow)"
                    }
                    Some(_) => "  ·  looking…",
                    None => "",
                };
                // A narrow window has no room for it next to the buttons.
                if ui.ctx().content_rect().width() >= 900.0 {
                    ui.label(
                        RichText::new(format!("{today}  ·  checked at {updated}{looking}"))
                            .color(pal().muted),
                    );
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let add = ui.add(primary_button("Add a project"));
                self.spots.add = Some(add.rect);
                if add.clicked() {
                    actions.push(Action::AddProject);
                }
                if ui
                    .add(soft_button("Edit list"))
                    .on_hover_text("Opens projects.toml in Notepad")
                    .clicked()
                {
                    actions.push(Action::EditList);
                }
                if let Some(hub) = &self.world.hub {
                    let r = ui.add_enabled(hub.found, soft_button("Open notes"));
                    let r = place_hover(r, hub);
                    if r.clicked()
                        && let Some(p) = &hub.path
                    {
                        actions.push(Action::Open(p.clone()));
                    }
                }
                if ui
                    .add(soft_button("Refresh"))
                    .on_hover_text("Look at every project again (F5)")
                    .clicked()
                {
                    actions.push(Action::Refresh);
                }
                guide::theme_menu(ui, actions);
            });
        });
    }

    fn banners(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if let Some(err) = self.world.list_error.clone() {
            warn_card(ui, |ui| {
                ui.label(
                    bold("Your project list has a mistake, so Home Base is showing the last list that worked.", 15.0)
                        .color(pal().warn_text),
                );
                ui.label(RichText::new(err).color(pal().warn_text));
                if ui.add(soft_button("Edit project list")).clicked() {
                    actions.push(Action::EditList);
                }
            });
            ui.add_space(12.0);
        }
        if !self.folder_writable {
            warn_card(ui, |ui| {
                ui.label(bold("Home Base can't save in this folder.", 15.0).color(pal().warn_text));
                ui.label(RichText::new(format!(
                    "Your focus and notes won't be kept. Move Home Base to a folder you can save in, like D:\\Home Base. (Now in: {})",
                    self.base.display()
                )).color(pal().warn_text));
            });
            ui.add_space(12.0);
        }
        if self.world.loaded_at.is_none() {
            card(ui, |ui| {
                ui.label(RichText::new("Looking at your projects…").color(pal().muted));
            });
            ui.add_space(12.0);
        }
    }

    /// The big card at the top: one project, one next step.
    fn hero(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let focus = self
            .state
            .focus
            .clone()
            .and_then(|n| self.project(&n).cloned());
        egui::Frame::new()
            .fill(pal().hero)
            .stroke(Stroke::new(1.0, pal().hero_edge))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(20))
            .shadow(soft_shadow())
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                match focus {
                    Some(p) => {
                        ui.label(bold("TODAY'S FOCUS", 12.0).color(pal().accent));
                        ui.horizontal_wrapped(|ui| {
                            ui.label(bold(&p.cfg.name, 24.0).color(pal().text));
                            state_chips(ui, &p);
                        });
                        worked_by_line(ui, &p);
                        ui.add_space(6.0);
                        match p.first_next() {
                            Some(n) => {
                                ui.label(RichText::new("Do this next:").color(pal().muted));
                                ui.label(RichText::new(short(n)).size(19.0).color(pal().text));
                                if let Some(then) = p.next.get(1) {
                                    ui.add_space(2.0);
                                    ui.label(RichText::new(format!("After that: {}", short(then))).color(pal().muted));
                                }
                            }
                            None => {
                                ui.label(RichText::new(
                                    "No next step is written down yet. Ask the AI you use to fill in Next step in this project's hand-off note.",
                                ).color(pal().muted));
                            }
                        }
                        if !p.cfg.waiting_on.trim().is_empty() {
                            ui.add_space(4.0);
                            let lead = waiting_lead(&p);
                            ui.label(RichText::new(format!("{lead}{}", p.cfg.waiting_on)).color(pal().warn_text));
                        }
                        ui.add_space(12.0);
                        ui.horizontal_wrapped(|ui| {
                            open_buttons(ui, &p, actions, true);
                            if ui
                                .add(soft_button("Pick another"))
                                .on_hover_text("Clear today's focus")
                                .clicked()
                            {
                                actions.push(Action::SetFocus(None));
                            }
                        });
                    }
                    None => {
                        ui.label(bold("TODAY'S FOCUS", 12.0).color(pal().accent));
                        ui.label(bold("Pick one project for today", 22.0).color(pal().text));
                        ui.label(RichText::new(
                            "One thing at a time. Pick a project here, or click one on the left and press Make it today's focus.",
                        ).color(pal().muted));
                        ui.add_space(10.0);
                        let active: Vec<String> = model::ordered(&self.world)
                            .into_iter()
                            .map(|i| &self.world.projects[i])
                            .filter(|p| p.slot() == State::Active)
                            .take(4)
                            .map(|p| p.cfg.name.clone())
                            .collect();
                        ui.horizontal_wrapped(|ui| {
                            for n in active {
                                if ui.add(soft_button(&n)).clicked() {
                                    actions.push(Action::SetFocus(Some(n)));
                                }
                            }
                        });
                    }
                }
            });
    }

    fn project_list(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .id(search_id())
                        .hint_text("Search projects (Ctrl+F)")
                        .margin(Margin::symmetric(12, 8))
                        .desired_width(f32::INFINITY),
                );
                if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.search.clear();
                }
                let searching = !self.search.trim().is_empty();
                let mut shown = 0;
                let order = model::ordered(&self.world);
                let hidden_states = [State::Idea, State::Done];
                let hidden_count = order
                    .iter()
                    .filter(|&&i| hidden_states.contains(&self.world.projects[i].slot()))
                    .count();
                for st in State::ALL {
                    let in_group: Vec<usize> = order
                        .iter()
                        .copied()
                        .filter(|&i| {
                            let p = &self.world.projects[i];
                            p.slot() == st && self.is_visible(p)
                        })
                        .collect();
                    shown += in_group.len();
                    if in_group.is_empty() {
                        continue;
                    }
                    ui.add_space(8.0);
                    ui.label(
                        bold(
                            format!("{}  ({})", st.label().to_uppercase(), in_group.len()),
                            12.0,
                        )
                        .color(pal().muted),
                    );
                    ui.add_space(4.0);
                    for i in in_group {
                        let p = &self.world.projects[i];
                        let selected = self.state.selected.as_deref() == Some(p.cfg.name.as_str());
                        let is_focus = self.state.focus.as_deref() == Some(p.cfg.name.as_str());
                        let r = project_row(ui, p, selected, is_focus, self.animate);
                        // Walking with the arrow keys keeps the picked row in sight.
                        if selected
                            && ui.input(|i| {
                                i.key_pressed(egui::Key::ArrowDown)
                                    || i.key_pressed(egui::Key::ArrowUp)
                            })
                        {
                            r.scroll_to_me(None);
                        }
                        if r.clicked() {
                            actions.push(Action::Select(p.cfg.name.clone()));
                        }
                        ui.add_space(6.0);
                    }
                }
                if searching && shown == 0 {
                    ui.add_space(8.0);
                    ui.label(RichText::new("No project matches.").color(pal().muted));
                }
                if hidden_count > 0 && !searching {
                    ui.add_space(8.0);
                    let label = if self.state.show_done {
                        "Hide done and ideas".to_owned()
                    } else {
                        format!("Show done and ideas ({hidden_count})")
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(label).color(pal().accent))
                                .frame(false),
                        )
                        .clicked()
                    {
                        self.state.show_done = !self.state.show_done;
                        self.save_state();
                    }
                }
                if self.world.projects.is_empty() {
                    ui.label(RichText::new("No projects yet.").color(pal().muted));
                }
            });
    }

    /// Everything about the selected project.
    fn details(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(p) = self
            .state
            .selected
            .clone()
            .and_then(|n| self.project(&n).cloned())
        else {
            return;
        };
        let is_focus = self.state.focus.as_deref() == Some(p.cfg.name.as_str());
        let news: Vec<_> = model::news_for(&self.world.news, &p.cfg.name)
            .into_iter()
            .cloned()
            .collect();
        if self.shown_since.0.as_ref() != Some(&p.cfg.name) {
            self.shown_since = (Some(p.cfg.name.clone()), Instant::now());
        }
        let fade = self.fade(ui.ctx(), self.shown_since.1);
        let grow = self.anim(0.45);
        let notes = &mut self.state.notes;
        let mut notes_changed = false;

        ui.scope(|ui| {
        ui.multiply_opacity(fade);
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(bold(&p.cfg.name, 22.0).color(pal().text));
                state_chips(ui, &p);
                if is_focus {
                    chip(ui, "Today's focus", pal().accent);
                }
            });
            if !p.cfg.what.trim().is_empty() {
                ui.label(RichText::new(&p.cfg.what).color(pal().muted));
            }
            if !p.cfg.waiting_on.trim().is_empty() {
                let lead = waiting_lead(&p);
                ui.label(
                    RichText::new(format!("{lead}{}", p.cfg.waiting_on)).color(pal().warn_text),
                );
            }
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                open_buttons(ui, &p, actions, false);
                if !is_focus && ui.add(soft_button("Make it today's focus")).clicked() {
                    actions.push(Action::SetFocus(Some(p.cfg.name.clone())));
                }
                if ui
                    .add(soft_button("Save an update"))
                    .on_hover_text("Paste the hand-off note a chat gave you, or write a short one yourself.")
                    .clicked()
                {
                    actions.push(Action::PasteUpdate(p.cfg.name.clone()));
                }
                if ui
                    .add(soft_button("Back up"))
                    .on_hover_text("Puts the project's folder and notes in zip files, in backups\\projects next to Home Base.")
                    .clicked()
                {
                    actions.push(Action::Backup(p.cfg.name.clone()));
                }
                ui.menu_button(RichText::new("Change state").color(pal().text), |ui| {
                    for st in State::ALL {
                        let on = st == p.cfg.state;
                        let text = RichText::new(st.label()).color(state_color(st));
                        if ui.add_enabled(!on, egui::Button::new(text)).clicked() {
                            actions.push(Action::SetState(p.cfg.name.clone(), st));
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text("Changes this project in projects.toml. The old version is kept.");
            });

            ui.add_space(14.0);
            section_title(ui, "Next steps");
            if p.next.is_empty() {
                ui.label(RichText::new("Nothing written down yet.").color(pal().muted));
            } else {
                for (i, n) in p.next.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(bold(format!("{}.", i + 1), 15.0).color(pal().accent));
                        let r = ui.label(RichText::new(short(n)).color(pal().text));
                        if short(n) != *n {
                            r.on_hover_text(n.as_str());
                        }
                    });
                }
                let status_name = p
                    .status_path
                    .as_ref()
                    .and_then(|s| s.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "the status note".into());
                let from = match p.next_source {
                    NextSource::Handoff if p.next.len() > 1 => {
                        format!("Step 1 from the hand-off note, the rest from {status_name}")
                    }
                    NextSource::Handoff => "From the hand-off note".into(),
                    NextSource::StatusNote => format!(
                        "From {}",
                        p.status_path
                            .as_ref()
                            .and_then(|s| s.file_name())
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "the status note".into())
                    ),
                    NextSource::ProjectList => "From your project list".into(),
                    NextSource::None => String::new(),
                };
                ui.label(RichText::new(from).size(12.0).color(pal().muted));
            }

            if p.status_shared {
                ui.label(
                    RichText::new("Its status note is shared with other projects, so only this project's own step is shown.")
                        .size(12.0)
                        .color(pal().muted),
                );
            }

            let total = p.status.done + p.status.open;
            if total > 0 {
                let part = ui.ctx().animate_value_with_time(
                    egui::Id::unique("home-base-progress"),
                    p.status.done as f32 / total as f32,
                    grow,
                );
                ui.add_space(10.0);
                ui.add(
                    egui::ProgressBar::new(part)
                        .fill(state_color(State::Active))
                        .corner_radius(CornerRadius::same(6))
                        .desired_height(18.0)
                        .text(
                            RichText::new(format!("{} of {total} checked off", p.status.done))
                                .color(pal().text),
                        ),
                );
            }

            if !p.handoff.is_empty() || p.handoff_stale {
                ui.add_space(14.0);
                section_title(ui, "Where we left off");
                worked_by_line(ui, &p);
                let h = &p.handoff;
                for (label, value) in [
                    ("Doing", &h.doing),
                    ("Last step finished", &h.last_step),
                    ("Don't", &h.dont),
                ] {
                    if !value.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{label}:")).color(pal().muted));
                            let r = ui.label(RichText::new(short(value)).color(pal().text));
                            if short(value) != *value {
                                r.on_hover_text(value);
                            }
                        });
                    }
                }
                if !h.open_questions.is_empty() {
                    ui.label(RichText::new("Open questions:").color(pal().muted));
                    for q in &h.open_questions {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("•").color(pal().warn_text));
                            ui.label(RichText::new(q).color(pal().warn_text));
                        });
                    }
                }
            }

            if !p.status.summary.is_empty() {
                ui.add_space(14.0);
                section_title(ui, "Where it stands");
                for s in &p.status.summary {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("•").color(pal().muted));
                        let r = ui.label(RichText::new(short(s)).color(pal().text));
                        if short(s) != *s {
                            r.on_hover_text(s.as_str());
                        }
                    });
                }
            }

            if !news.is_empty() {
                ui.add_space(14.0);
                section_title(ui, "News");
                for n in news.iter().take(5) {
                    news_item(ui, n);
                }
            }

            if !p.history.is_empty() {
                ui.add_space(14.0);
                section_title(ui, "Lately");
                for e in p.history.iter().take(4) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{}, {}:", e.who, pages::entry_age(e)))
                                .color(pal().muted),
                        );
                        ui.label(RichText::new(short(&e.did)).color(pal().text))
                            .on_hover_text(&e.did);
                    });
                }
            }

            ui.add_space(14.0);
            section_title(ui, "Places");
            // Room for the name on the left and "not found" on the right.
            let path_width = (ui.available_width() - 210.0).max(120.0);
            egui::Grid::new(("places", &p.cfg.name))
                .num_columns(3)
                .spacing(Vec2::new(12.0, 6.0))
                .show(ui, |ui| {
                    place_row(ui, "Folder", &p.folder, path_width);
                    if p.notes_folder.is_set() {
                        place_row(ui, "Notes folder", &p.notes_folder, path_width);
                    }
                    let handoff_place = Place {
                        raw: String::new(),
                        path: p.handoff_path.clone(),
                        found: p.handoff_found,
                    };
                    place_row(ui, "Hand-off note", &handoff_place, path_width);
                    let status_place = Place {
                        raw: p
                            .status_path
                            .as_ref()
                            .map(|s| s.display().to_string())
                            .unwrap_or_default(),
                        path: p.status_path.clone(),
                        found: p.status_found,
                    };
                    place_row(ui, "Status note", &status_place, path_width);
                    place_row(ui, "App", &p.app, path_width);
                    for (name, place) in &p.links {
                        place_row(ui, name, place, path_width);
                    }
                });
            if p.status_found {
                let when = model::fmt_time(p.status_modified);
                if !when.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "Status note last changed {}",
                            ago(p.status_modified, &when)
                        ))
                        .size(12.0)
                        .color(pal().muted),
                    );
                }
            }

            ui.add_space(14.0);
            section_title(ui, "Your note");
            let note = notes.entry(p.cfg.name.clone()).or_default();
            let r = ui.add(
                egui::TextEdit::multiline(note)
                    .id_salt(("home-base-note", &p.cfg.name))
                    .hint_text("Anything you want to remember about this project. Saved by itself.")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            notes_changed = r.changed();
        });
        });
        if notes_changed {
            self.notes_dirty_since = Some(Instant::now());
        }
    }

    /// News that names no project in the list.
    fn general_news(&self, ui: &mut egui::Ui) {
        let names: Vec<String> = self
            .world
            .projects
            .iter()
            .map(|p| p.cfg.name.trim().to_lowercase())
            .collect();
        let general: Vec<_> = self
            .world
            .news
            .iter()
            .filter(|n| !names.contains(&n.project.trim().to_lowercase()))
            .take(8)
            .collect();
        if general.is_empty() && self.world.problems.is_empty() {
            return;
        }
        ui.add_space(14.0);
        card(ui, |ui| {
            section_title(ui, "Other news");
            for n in general {
                news_item(ui, n);
            }
            for prob in &self.world.problems {
                ui.label(RichText::new(prob).size(12.0).color(pal().warn_text));
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Small building blocks.

/// Use Segoe UI, the Windows font, with a real semibold for titles. Falls back to
/// the built-in font when a file is missing. (The Linux paths are for testing only.)
fn install_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily};
    let read_first = |paths: &[&str]| paths.iter().find_map(|p| std::fs::read(p).ok());
    let mut fonts = FontDefinitions::default();
    let regular = read_first(&[
        r"C:\Windows\Fonts\segoeui.ttf",
        "/usr/share/fonts/truetype/crosextra/Carlito-Regular.ttf",
    ]);
    let bold = read_first(&[
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        "/usr/share/fonts/truetype/crosextra/Carlito-Bold.ttf",
    ]);
    let mut proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(bytes) = regular {
        fonts.font_data.insert(
            "ui".into(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        proportional.insert(0, "ui".into());
    }
    let mut bold_family = proportional.clone();
    if let Some(bytes) = bold {
        fonts.font_data.insert(
            "ui-bold".into(),
            std::sync::Arc::new(FontData::from_owned(bytes)),
        );
        bold_family.insert(0, "ui-bold".into());
    }
    fonts
        .families
        .insert(FontFamily::Proportional, proportional);
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_family);
    ctx.set_fonts(fonts);
}

/// Text in the semibold title font.
fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .size(size)
        .family(egui::FontFamily::Name("bold".into()))
}

/// One short sentence for tight spots (the focus card and the list).
fn short(s: &str) -> String {
    const SOFT: usize = 150;
    if s.chars().count() <= SOFT {
        return s.to_owned();
    }
    for (i, _) in s.match_indices(". ").chain(s.match_indices("; ")) {
        let n = s[..i].chars().count();
        if (25..=200).contains(&n) {
            return format!("{}.", &s[..i]);
        }
    }
    let cut: String = s.chars().take(SOFT).collect();
    format!("{}…", cut.trim_end())
}

fn apply_style(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(15.0));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(22.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(13.0));
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
    });
    apply_colors(ctx);
}

/// Put the chosen look's colors in place, the window's own title bar included.
fn apply_colors(ctx: &egui::Context) {
    let p = pal();
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = p.bg;
        v.window_fill = p.card;
        v.window_stroke = Stroke::new(1.0, p.edge);
        v.extreme_bg_color = p.input;
        v.text_edit_bg_color = Some(p.input);
        v.override_text_color = None;
        v.selection.bg_fill = p.select;
        v.selection.stroke = Stroke::new(1.0, p.accent);
        v.hyperlink_color = p.accent;
        v.warn_fg_color = p.warn_text;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.noninteractive,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(9);
            w.fg_stroke = Stroke::new(1.0, p.text);
            w.bg_stroke = Stroke::new(1.0, p.edge);
            w.bg_fill = p.button;
            w.weak_bg_fill = p.button;
        }
        v.widgets.noninteractive.weak_bg_fill = p.card;
        v.widgets.hovered.weak_bg_fill = p.button_hover;
        v.widgets.hovered.bg_fill = p.button_hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.active.weak_bg_fill = p.button_hover;
        v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    });
}

/// The soft two-color background behind everything.
fn paint_background(ui: &egui::Ui) {
    let r = ui.ctx().content_rect();
    let p = pal();
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), p.bg_glow);
    m.colored_vertex(r.right_top(), p.bg);
    m.colored_vertex(r.right_bottom(), p.bg_glow);
    m.colored_vertex(r.left_bottom(), p.bg);
    m.add_triangle(0, 1, 3);
    m.add_triangle(1, 2, 3);
    ui.painter().add(egui::Shape::mesh(m));
}

fn soft_shadow() -> Shadow {
    Shadow {
        offset: [0, 2],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(90),
    }
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(pal().card)
        .stroke(Stroke::new(1.0, pal().edge))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(18))
        .shadow(soft_shadow())
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn warn_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(pal().warn_bg)
        .stroke(Stroke::new(1.0, pal().warn_edge))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(bold(text, 13.0).color(pal().muted));
    ui.add_space(2.0);
}

fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(bold(text, 15.0).color(pal().accent_ink))
        .fill(pal().accent_fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(9))
        .min_size(Vec2::new(0.0, 34.0))
}

fn soft_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_owned()).color(pal().text))
        .fill(pal().button)
        .stroke(Stroke::new(1.0, pal().edge))
        .corner_radius(CornerRadius::same(9))
        .min_size(Vec2::new(0.0, 34.0))
}

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.14))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(bold(text, 12.5).color(color));
        });
}

/// What a new user sees before the first project.
fn welcome(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    card(ui, |ui| {
        ui.label(bold("Welcome to Home Base", 26.0).color(pal().text));
        ui.label(
            RichText::new("One place for all your projects, shared by you, Claude and ChatGPT.")
                .size(17.0)
                .color(pal().muted),
        );
        ui.add_space(14.0);
        for (n, title, what) in [
            (
                "1",
                "Add a project",
                "Give it a name and paste the folder it lives in.",
            ),
            (
                "2",
                "Connect your AIs",
                "Open the AIs tab, copy the start text, paste it into Claude or ChatGPT.",
            ),
            (
                "3",
                "Watch them work",
                "Who is on what, which step, and what they need from you, live.",
            ),
        ] {
            ui.horizontal(|ui| {
                chip(ui, n, pal().accent);
                ui.vertical(|ui| {
                    ui.label(bold(title, 17.0).color(pal().text));
                    ui.label(RichText::new(what).color(pal().muted));
                });
            });
            ui.add_space(8.0);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add(primary_button("Add a project")).clicked() {
                actions.push(Action::AddProject);
            }
            if ui.add(soft_button("New to this? Open Learn")).clicked() {
                actions.push(Action::OpenLearn);
            }
            if ui
                .add(soft_button("Look at a sample"))
                .on_hover_text("Adds a small made-up project with every note filled in")
                .clicked()
            {
                actions.push(Action::AddSample);
            }
        });
    });
}

/// The state, and the project's own one next to it while somebody works on a paused,
/// waiting or finished project.
fn state_chips(ui: &mut egui::Ui, p: &ProjectView) {
    let now = p.slot();
    let text = if p.is_working() {
        "Being worked on"
    } else {
        now.label()
    };
    chip(ui, text, state_color(now));
    if now != p.cfg.state {
        chip(
            ui,
            &format!("{} when nobody is on it", p.cfg.state.label()),
            pal().muted,
        );
    }
}

fn waiting_lead(p: &ProjectView) -> &'static str {
    match (p.cfg.state, p.is_working()) {
        (State::Waiting, false) => "Waiting on: ",
        (State::Waiting, true) => "Still waiting on: ",
        _ => "",
    }
}

/// Hover text for a place: the full path and whether it was found.
fn place_hover(r: egui::Response, place: &Place) -> egui::Response {
    let path = place
        .path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    if place.found {
        r.on_hover_text(path)
    } else {
        r.on_disabled_hover_text(format!("Not found on this PC:\n{path}"))
    }
}

/// Open folder, Start app, Read status note, plus the extra links in the list.
fn open_buttons(ui: &mut egui::Ui, p: &ProjectView, actions: &mut Vec<Action>, hero: bool) {
    let folder_btn = if hero {
        primary_button("Open folder")
    } else {
        soft_button("Open folder")
    };
    let r = ui.add_enabled(p.folder.found, folder_btn);
    let r = if p.folder.is_set() {
        place_hover(r, &p.folder)
    } else {
        r.on_disabled_hover_text("No folder in the project list yet")
    };
    if r.clicked()
        && let Some(f) = &p.folder.path
    {
        actions.push(Action::Open(f.clone()));
    }

    if p.app.is_set() {
        let r = place_hover(
            ui.add_enabled(p.app.found, soft_button("Start app")),
            &p.app,
        );
        if r.clicked()
            && let Some(a) = &p.app.path
        {
            actions.push(Action::Open(a.clone()));
        }
    }

    if let Some(s) = &p.status_path {
        let r = ui.add_enabled(p.status_found, soft_button("Read status note"));
        let r = if p.status_found {
            r.on_hover_text(s.display().to_string())
        } else {
            r.on_disabled_hover_text(format!("Not found on this PC:\n{}", s.display()))
        };
        if r.clicked() {
            actions.push(Action::Open(s.clone()));
        }
    }

    if let Some(h) = &p.handoff_path
        && !hero
    {
        let r = ui.add_enabled(p.handoff_found, soft_button("Read hand-off"));
        let r = if p.handoff_found {
            r.on_hover_text(h.display().to_string())
        } else {
            r.on_disabled_hover_text(format!("Not found on this PC:\n{}", h.display()))
        };
        if r.clicked() {
            actions.push(Action::Open(h.clone()));
        }
    }
    if ui
        .add(soft_button("Copy start prompt"))
        .on_hover_text("Copies a message for Claude or ChatGPT: read the hub, read this project's hand-off note, keep going.")
        .clicked()
    {
        actions.push(Action::CopyPrompt(p.cfg.name.clone()));
    }

    if !hero {
        for (name, place) in &p.links {
            let r = place_hover(ui.add_enabled(place.found, soft_button(name)), place);
            if r.clicked()
                && let Some(path) = &place.path
            {
                actions.push(Action::Open(path.clone()));
            }
        }
    }
}

/// One line of the Places grid. Long paths are cut to `path_width` (the whole path shows on hover), so they
/// never push the card past the edge of the window.
fn place_row(ui: &mut egui::Ui, label: &str, place: &Place, path_width: f32) {
    ui.label(RichText::new(label).color(pal().muted));
    if place.is_set() {
        let shown = place
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| place.raw.clone());
        ui.scope(|ui| {
            ui.set_max_width(path_width);
            ui.add(
                egui::Label::new(RichText::new(shown).monospace().color(pal().text))
                    .selectable(true)
                    .truncate(),
            );
        });
        if place.found {
            ui.label(RichText::new("found").size(12.5).color(pal().good));
        } else {
            ui.label(RichText::new("not found").size(12.5).color(pal().warn_text));
        }
    } else {
        ui.label(RichText::new("not set yet").color(pal().muted));
        ui.label("");
    }
    ui.end_row();
}

fn news_item(ui: &mut egui::Ui, n: &crate::feeds::FeedItem) {
    let color = if n.is_warning() {
        pal().warn_text
    } else {
        pal().text
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(bold(&n.from, 15.0).color(color));
        let when = if n.time.trim().is_empty() {
            model::fmt_time(n.modified)
        } else {
            n.time.clone()
        };
        ui.label(RichText::new(when).size(12.0).color(pal().muted));
    });
    ui.label(RichText::new(&n.message).color(color));
    if !n.next.is_empty() {
        ui.label(RichText::new(format!("Next: {}", n.next)).color(pal().muted));
    }
    ui.add_space(6.0);
}

/// One row in the project list.
fn project_row(
    ui: &mut egui::Ui,
    p: &ProjectView,
    selected: bool,
    is_focus: bool,
    animate: bool,
) -> egui::Response {
    let fill = if selected {
        pal().row_selected
    } else {
        pal().row
    };
    let stroke = if selected {
        Stroke::new(1.5, pal().accent)
    } else {
        Stroke::new(1.0, pal().edge)
    };
    let inner = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                dot(ui, state_color(p.slot()), 5.0);
                ui.add(egui::Label::new(bold(&p.cfg.name, 15.0).color(pal().text)).truncate());
                if is_focus {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(bold("FOCUS", 11.0).color(pal().accent));
                    });
                }
            });
            let line = p
                .is_working()
                .then(|| short(&p.step()))
                .or_else(|| p.first_next().map(short))
                .or_else(|| (!p.cfg.waiting_on.is_empty()).then(|| p.cfg.waiting_on.clone()))
                .unwrap_or_else(|| "No next step yet".to_owned());
            ui.add(egui::Label::new(RichText::new(line).size(13.0).color(pal().muted)).truncate());
            if !p.handoff.last_worked_by.is_empty()
                || p.handoff_stale
                || !p.handoff.working_now.is_empty()
            {
                let mut who = p.handoff.last_worked_by.clone();
                if !p.handoff.when.is_empty() {
                    who = format!("{who}, {}", p.handoff.when);
                }
                let (text, color) = if p.forgot_check_out() {
                    (quiet_text(p), pal().warn_text)
                } else if p.is_working() {
                    (
                        format!("{} is working on it now", p.handoff.working_now),
                        pal().accent,
                    )
                } else if p.handoff_stale {
                    let lead = if who.is_empty() {
                        String::new()
                    } else {
                        format!("{who} · ")
                    };
                    (
                        format!("{lead}hand-off may be out of date"),
                        pal().warn_text,
                    )
                } else {
                    (format!("Last: {who}"), pal().muted)
                };
                ui.horizontal(|ui| {
                    if p.is_working() {
                        breathing_dot(ui, animate);
                    }
                    ui.add(
                        egui::Label::new(RichText::new(text).size(12.0).color(color)).truncate(),
                    );
                });
            }
        });
    row_response(
        ui,
        inner.response.rect,
        ("home-base-row", &p.cfg.name),
        selected,
    )
}

/// Makes a drawn row clickable, with a soft light that fades in under the mouse.
fn row_response(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: bool,
) -> egui::Response {
    let id = ui.make_persistent_id(id);
    let r = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let glow = ui
        .ctx()
        .animate_bool_with_time(id.with("glow"), r.hovered() && !selected, 0.12);
    if glow > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(12),
            Color32::from_white_alpha((9.0 * glow) as u8),
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, pal().accent.gamma_multiply(0.6 * glow)),
            egui::StrokeKind::Inside,
        );
    }
    r
}

/// A dot that slowly breathes next to "is working on it now". Only while the window is in
/// front, so it costs nothing during a game.
fn breathing_dot(ui: &mut egui::Ui, animate: bool) {
    let front = ui.input(|i| i.viewport().focused.unwrap_or(false));
    let level = if animate && front {
        ui.ctx().request_repaint_after(Duration::from_millis(66));
        let t = ui.input(|i| i.time);
        0.65 + 0.35 * (t * 2.2).sin() as f32
    } else {
        1.0
    };
    dot(ui, pal().accent.gamma_multiply(level), 3.5);
}

/// For a check-in that was never closed.
fn quiet_text(p: &ProjectView) -> String {
    let age = p
        .check_in_age()
        .map(activity::rough_age)
        .unwrap_or_default();
    format!(
        "{} went quiet {age} and never checked out",
        p.handoff.working_now
    )
}

fn search_id() -> egui::Id {
    egui::Id::unique("home-base-search")
}

/// "Last worked on by ChatGPT, 2026-12-21 10:40" plus the out-of-date warning.
fn worked_by_line(ui: &mut egui::Ui, p: &ProjectView) {
    let h = &p.handoff;
    if !h.last_worked_by.is_empty() {
        let when = if !h.when.is_empty() {
            let age = activity::parse_when(&h.when)
                .filter(|_| h.when.len() > 10)
                .map(|t| format!(", {}", activity::rough_age(activity::secs_since(t))))
                .unwrap_or_default();
            format!("{age} ({})", h.when.trim_end_matches(" (Eastern)"))
        } else if p.handoff_modified.is_some() {
            format!(", note saved {}", model::fmt_time(p.handoff_modified))
        } else {
            String::new()
        };
        ui.label(
            RichText::new(format!("Last worked on by {}{when}", h.last_worked_by))
                .color(pal().muted),
        );
    }
    if p.forgot_check_out() {
        ui.label(
            RichText::new(format!(
                "{}. If it's no longer running, the next AI can take over with your OK.",
                quiet_text(p)
            ))
            .color(pal().warn_text),
        );
    }
    if p.is_working() {
        ui.label(RichText::new(format!("Now: {}", p.step())).color(pal().text));
        ui.label(
            RichText::new(format!(
                "{} is working on this right now. Check with it before another AI starts here.",
                h.working_now
            ))
            .color(pal().accent),
        );
    }
    if p.handoff_stale {
        ui.label(
            RichText::new(
                "Files in this project changed after its hand-off note was written, so the note may be out of date. Ask the AI you use next to check it first.",
            )
            .color(pal().warn_text),
        );
    }
}

/// "2 hours ago (2026-12-21 10:40)".
fn ago(t: Option<SystemTime>, stamp: &str) -> String {
    let Some(t) = t else { return stamp.to_owned() };
    let secs = SystemTime::now()
        .duration_since(t)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let rough = activity::rough_age(secs);
    format!("{rough} ({stamp})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ago_reads_well() {
        let now = SystemTime::now();
        assert!(ago(Some(now), "x").starts_with("just now"));
        assert!(ago(Some(now - Duration::from_secs(7200)), "x").starts_with("2 hours ago"));
        assert!(ago(Some(now - Duration::from_secs(3 * 86_400)), "x").starts_with("3 days ago"));
        assert_eq!(ago(None, "x"), "x");
    }
}
