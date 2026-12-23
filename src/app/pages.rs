//! The pages next to Projects (For you, Activity, AIs), the tab bar, and the small box
//! for saving a chat's hand-off note.

use super::*;
use crate::activity::{self, Entry, Family};
use home_base::update;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Projects,
    ForYou,
    Activity,
    Ais,
    Learn,
}

impl Page {
    pub(super) const ALL: [Page; 5] = [
        Page::Projects,
        Page::ForYou,
        Page::Activity,
        Page::Ais,
        Page::Learn,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Page::Projects => "Projects",
            Page::ForYou => "For you",
            Page::Activity => "Activity",
            Page::Ais => "AIs",
            Page::Learn => "Learn",
        }
    }

    pub(super) fn from_label(s: Option<&str>) -> Page {
        Page::ALL
            .into_iter()
            .find(|p| s.is_some_and(|s| s == p.label()))
            .unwrap_or(Page::Projects)
    }
}

/// A chat's note being pasted in.
pub(super) struct PasteBox {
    project: String,
    text: String,
    /// Writing it here instead of pasting a chat's note.
    own: bool,
    did: String,
    next: String,
    ask: String,
    problem: Option<String>,
    just_opened: bool,
}

impl PasteBox {
    pub(super) fn new(project: String) -> Self {
        Self {
            project,
            text: String::new(),
            own: false,
            did: String::new(),
            next: String::new(),
            ask: String::new(),
            problem: None,
            just_opened: true,
        }
    }
}

/// A project being added.
#[derive(Default)]
pub(super) struct AddBox {
    new: update::NewProject,
    problem: Option<String>,
    opened: bool,
}

impl AddBox {
    pub(super) fn of(kind: home_base::learn::Kind) -> Self {
        let mut b = Self::default();
        b.new.kind = kind;
        b
    }
}

/// One thing that needs the user's eyes.
pub(super) struct Attention {
    pub(super) project: Option<String>,
    pub(super) what: String,
    /// Counted in the number on the tab (waiting and small notes are not).
    pub(super) counts: bool,
    pub(super) kind: &'static str,
}

const QUESTIONS: &str = "Questions for you";
const WAITING: &str = "Waiting on you or something else";
const CHECK: &str = "Worth a look";

pub(super) fn attention(world: &World) -> Vec<Attention> {
    let mut v = Vec::new();
    let mut add = |project: Option<&str>, kind, counts, what: String| {
        v.push(Attention {
            project: project.map(str::to_owned),
            what,
            counts,
            kind,
        });
    };
    for d in world.drives.iter().filter(|d| d.is_low()) {
        add(
            None,
            CHECK,
            true,
            format!("{}. Under 20 GB free is marked.", d.free_text()),
        );
    }
    for p in model::ordered(world)
        .into_iter()
        .map(|i| &world.projects[i])
    {
        let name = Some(p.cfg.name.as_str());
        for q in &p.handoff.open_questions {
            add(name, QUESTIONS, true, q.clone());
        }
        if p.slot() == State::Waiting && !p.cfg.waiting_on.trim().is_empty() {
            add(name, WAITING, false, p.cfg.waiting_on.clone());
        }
        if let Some(age) = p.check_in_age().filter(|_| p.forgot_check_out()) {
            add(
                name,
                CHECK,
                true,
                format!(
                    "{} checked in and hasn't written since {}. It may have stopped without checking out.",
                    p.handoff.working_now,
                    activity::rough_age(age)
                ),
            );
        }
        if p.slot() == State::Done {
            continue;
        }
        if p.handoff_stale {
            add(
                name,
                CHECK,
                true,
                "Files changed after the hand-off note was written, so the note may be out of date.".into(),
            );
        }
        for (label, place) in p.missing_places() {
            add(
                name,
                CHECK,
                true,
                format!(
                    "{label} not found: {}",
                    place
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                ),
            );
        }
    }
    v
}

/// What changed between two looks: who started, who finished, new questions for the user.
pub(super) fn changes(old: &World, new: &World) -> Vec<String> {
    let mut v = Vec::new();
    if old.loaded_at.is_none() {
        return v;
    }
    for p in &new.projects {
        let Some(o) = old.projects.iter().find(|o| o.cfg.name == p.cfg.name) else {
            continue;
        };
        let (h, was) = (&p.handoff, &o.handoff);
        let name = &p.cfg.name;
        let done = |h: &home_base::handoff::Handoff| (h.when.clone(), h.last_step.clone());
        if done(h) != done(was) && !h.last_worked_by.is_empty() && !h.last_step.is_empty() {
            v.push(format!(
                "{} finished on {name}: {}",
                h.last_worked_by,
                short(&h.last_step)
            ));
        }
        if p.is_working() && h.working_now != was.working_now {
            v.push(format!(
                "{} started on {name}: {}",
                h.working_now,
                short(&p.step())
            ));
        }
        for q in h
            .open_questions
            .iter()
            .filter(|q| !was.open_questions.contains(q))
        {
            v.push(format!("Question for you on {name}: {}", short(q)));
        }
    }
    v
}

fn family_color(f: Family) -> Color32 {
    match f {
        Family::Claude => pal().waiting,
        Family::ChatGpt => pal().accent,
        Family::You => pal().good,
        Family::Other => pal().idea,
    }
}

impl HomeBase {
    pub(super) fn go_to(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_since = Instant::now();
            self.state.page = Some(page.label().to_owned());
        }
    }

    /// The tabs, with the facts the user looks for first on the right.
    pub(super) fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let count = attention(&self.world).iter().filter(|a| a.counts).count();
        let mut clicked = None;
        let mut help = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut under: Option<egui::Rect> = None;
            self.spots.tabs.clear();
            for (i, page) in Page::ALL.into_iter().enumerate() {
                let on = page == self.page;
                let label = if page == Page::ForYou && count > 0 {
                    format!("{}  {count}", page.label())
                } else {
                    page.label().to_owned()
                };
                let color = if on { pal().accent } else { pal().muted };
                let r = ui
                    .add(
                        egui::Button::new(bold(label, 15.0).color(color))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(0.0, 34.0)),
                    )
                    .on_hover_text(format!("Ctrl+{}", i + 1));
                self.spots.tabs.push(r.rect);
                if on {
                    under = Some(r.rect);
                }
                if r.clicked() {
                    clicked = Some(page);
                }
            }
            let r = ui
                .add(
                    egui::Button::new(bold("Help", 15.0).color(pal().muted))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(0.0, 34.0)),
                )
                .on_hover_text("F1");
            self.spots.help = Some(r.rect);
            help = r.clicked();
            // The line under the open tab slides to the next one.
            if let Some(r) = under {
                let t = self.anim(0.18);
                let x = ui.ctx().animate_value_with_time(
                    egui::Id::unique("home-base-tab-x"),
                    r.left(),
                    t,
                );
                let w = ui.ctx().animate_value_with_time(
                    egui::Id::unique("home-base-tab-w"),
                    r.width(),
                    t,
                );
                let line = egui::Rect::from_min_size(
                    egui::pos2(x + 12.0, r.bottom() - 1.0),
                    Vec2::new((w - 24.0).max(8.0), 3.0),
                );
                ui.painter()
                    .rect_filled(line, CornerRadius::same(2), pal().accent);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for d in self.world.drives.iter().rev() {
                    let color = if d.is_low() {
                        pal().warn_text
                    } else {
                        pal().muted
                    };
                    pill(ui, &d.free_text(), color).on_hover_text(format!(
                        "{} GB in all. Under 20 GB free is marked.",
                        d.total >> 30
                    ));
                }
            });
        });
        if let Some(p) = clicked {
            self.go_to(p);
        }
        if help {
            self.open_help();
        }
    }

    /// Always at the top, on every tab: what is being worked on, by whom, and which step.
    pub(super) fn now_strip(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.world.loaded_at.is_none() {
            return;
        }
        let busy: Vec<&ProjectView> = model::ordered(&self.world)
            .into_iter()
            .map(|i| &self.world.projects[i])
            .filter(|p| p.is_working())
            .collect();
        if busy.is_empty() {
            let r = ui.label(
                RichText::new("Nobody is working on a project right now.")
                    .size(13.0)
                    .color(pal().muted),
            );
            self.spots.now = Some(r.rect);
            return;
        }
        ui.label(
            bold(format!("BEING WORKED ON RIGHT NOW  ({})", busy.len()), 12.0).color(pal().accent),
        );
        const GAP: f32 = 10.0;
        let room = ui.available_width();
        let columns = ((room / 300.0) as usize).clamp(1, 4).min(busy.len());
        let width = (room - GAP * (columns as f32 - 1.0)) / columns as f32;
        const ROWS: usize = 2;
        self.spots.now = None;
        for row in busy.chunks(columns).take(ROWS) {
            let r = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for p in row {
                    if now_card(ui, p, width, self.animate).clicked() {
                        actions.push(Action::ShowProject(p.cfg.name.clone()));
                    }
                }
            });
            let r = r.response.rect;
            self.spots.now = Some(self.spots.now.map_or(r, |x| x.union(r)));
        }
        let hidden = busy.len().saturating_sub(columns * ROWS);
        if hidden > 0 {
            let more =
                egui::Button::new(RichText::new(format!("and {hidden} more")).color(pal().accent))
                    .frame(false);
            if ui.add(more).clicked() {
                self.go_to(Page::Ais);
            }
        }
    }

    pub(super) fn for_you_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let all = attention(&self.world);
        page_title(
            ui,
            "For you",
            "What needs an answer or a look from you, from every project.",
        );
        if all.is_empty() && self.world.problems.is_empty() {
            card(ui, |ui| {
                ui.label(bold("Nothing needs you right now.", 17.0).color(pal().text));
                ui.label(
                    RichText::new("Questions from any AI show up here by themselves.")
                        .color(pal().muted),
                );
            });
            return;
        }
        for kind in [QUESTIONS, WAITING, CHECK] {
            let some: Vec<&Attention> = all.iter().filter(|a| a.kind == kind).collect();
            if some.is_empty() {
                continue;
            }
            card(ui, |ui| {
                section_title(ui, kind);
                for (i, a) in some.iter().enumerate() {
                    if i > 0 {
                        ui.separator();
                    }
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 90.0).max(200.0));
                            if let Some(p) = &a.project {
                                ui.label(bold(p, 15.0).color(pal().text));
                            }
                            let color = if kind == WAITING {
                                pal().muted
                            } else {
                                pal().warn_text
                            };
                            ui.label(RichText::new(&a.what).color(color));
                        });
                        if let Some(p) = &a.project
                            && ui.add(soft_button("Open")).clicked()
                        {
                            actions.push(Action::ShowProject(p.clone()));
                        }
                    });
                }
            });
            ui.add_space(12.0);
        }
        if !self.world.problems.is_empty() {
            card(ui, |ui| {
                section_title(ui, "News files that couldn't be read");
                for p in &self.world.problems {
                    ui.label(RichText::new(p).color(pal().warn_text));
                }
            });
        }
    }

    pub(super) fn activity_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        page_title(
            ui,
            "Activity",
            "What every AI finished, newest first, from each project's history note.",
        );
        ui.horizontal_wrapped(|ui| {
            let mut pick = |ui: &mut egui::Ui, label: &str, f: Option<Family>| {
                let on = self.activity_of == f;
                let b = soft_button(label);
                let b = if on {
                    b.fill(pal().select).stroke(Stroke::new(1.0, pal().accent))
                } else {
                    b
                };
                if ui.add(b).clicked() {
                    self.activity_of = f;
                }
            };
            pick(ui, "Everyone", None);
            for f in [Family::Claude, Family::ChatGpt, Family::Other, Family::You] {
                if self
                    .world
                    .activity
                    .iter()
                    .any(|e| activity::family(&e.who) == f)
                {
                    pick(ui, f.label(), Some(f));
                }
            }
        });
        ui.add_space(10.0);
        let shown: Vec<&Entry> = self
            .world
            .activity
            .iter()
            .filter(|e| {
                self.activity_of
                    .is_none_or(|f| activity::family(&e.who) == f)
            })
            .take(80)
            .collect();
        if shown.is_empty() {
            ui.label(RichText::new("No history yet.").color(pal().muted));
        }
        let today = chrono::Local::now().date_naive();
        let mut day = None;
        for (i, e) in shown.iter().enumerate() {
            let d = e.time.map(|t| t.date());
            if d != day {
                day = d;
                let title = match d {
                    Some(d) if d == today => "Today".to_owned(),
                    Some(d) if Some(d) == today.pred_opt() => "Yesterday".to_owned(),
                    Some(d) => d.format("%A, %B %-d").to_string(),
                    None => "Earlier".to_owned(),
                };
                ui.add_space(if i == 0 { 0.0 } else { 8.0 });
                ui.label(bold(title.to_uppercase(), 12.0).color(pal().muted));
                ui.add_space(4.0);
            }
            if entry_row(ui, e, i).clicked() {
                actions.push(Action::ShowProject(e.project.clone()));
            }
            ui.add_space(6.0);
        }
    }

    pub(super) fn ais_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        page_title(
            ui,
            "AIs",
            "Who is on what, and how each one joins in. They all read the same notes.",
        );
        let cards: [(&str, Family, &str); 3] = [
            (
                "Claude",
                Family::Claude,
                "Claude Code reads the notes and checks in by itself. Claude chat can't open your files: copy it the catch-up, then save its note here.",
            ),
            (
                "ChatGPT (and Codex)",
                Family::ChatGpt,
                "Codex reads the notes and checks in by itself. ChatGPT can't open your files: copy it the catch-up, then save its note here.",
            ),
            (
                "Any other AI",
                Family::Other,
                "An AI that can open files and run a command joins the same way. For any other chat, use the catch-up.",
            ),
        ];
        for (name, fam, how) in cards {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    dot(ui, family_color(fam), 6.0);
                    ui.label(bold(name, 18.0).color(pal().text));
                });
                ui.label(RichText::new(how).color(pal().muted));
                ui.add_space(6.0);
                for p in &self.world.projects {
                    let now = &p.handoff.working_now;
                    if now.is_empty() || activity::family(now) != fam {
                        continue;
                    }
                    if p.forgot_check_out() {
                        ui.label(
                            RichText::new(format!("{}: {}", p.cfg.name, quiet_text(p)))
                                .color(pal().warn_text),
                        );
                        continue;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Working now:").color(pal().accent));
                        ui.label(
                            RichText::new(format!("{} ({now})", p.cfg.name)).color(pal().text),
                        );
                    });
                    for (k, v) in [
                        (
                            "Step",
                            p.step().trim_start_matches("Next step: ").to_owned(),
                        ),
                        ("Finished before that", p.handoff.last_step.clone()),
                    ] {
                        if !v.is_empty() {
                            ui.label(
                                RichText::new(format!("    {k}: {}", short(&v)))
                                    .size(13.0)
                                    .color(pal().muted),
                            )
                            .on_hover_text(v);
                        }
                    }
                }
                let last = self
                    .world
                    .activity
                    .iter()
                    .find(|e| activity::family(&e.who) == fam);
                if let Some(e) = last {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Last finished:").color(pal().muted));
                        ui.label(
                            RichText::new(format!(
                                "{}, {}: {}",
                                e.project,
                                entry_age(e),
                                short(&e.did)
                            ))
                            .color(pal().text),
                        )
                        .on_hover_text(&e.did);
                    });
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                            .add(soft_button("Copy start text"))
                            .on_hover_text("For an AI that can open files on this PC: read the hub, list every project, ask you which one.")
                            .clicked()
                    {
                        actions.push(Action::CopyCatchUp(false));
                    }
                    if ui
                        .add(soft_button("Copy catch-up for a chat"))
                        .on_hover_text("For a chat that can't open your files. It holds the start page, the rules and where every project stands, so it's long.")
                        .clicked()
                    {
                        actions.push(Action::CopyCatchUp(true));
                    }
                });
            });
            ui.add_space(12.0);
        }
        card(ui, |ui| {
            let missing = self
                .world
                .hub_files
                .iter()
                .filter(|(_, p)| !p.found)
                .count();
            section_title(ui, "The notes every AI needs");
            let (text, color) = if self.world.hub_files.is_empty() {
                (
                    "The hub folder is not set in projects.toml.".to_owned(),
                    pal().warn_text,
                )
            } else if missing == 0 {
                ("All here.".to_owned(), pal().good)
            } else {
                (format!("{missing} missing."), pal().warn_text)
            };
            ui.label(RichText::new(text).color(color));
            let path_width = (ui.available_width() - 290.0).max(120.0);
            egui::Grid::new("hub-files")
                .num_columns(3)
                .spacing(Vec2::new(12.0, 6.0))
                .show(ui, |ui| {
                    for (name, place) in &self.world.hub_files {
                        place_row(ui, name, place, path_width);
                    }
                });
            let bare: Vec<&str> = self
                .world
                .projects
                .iter()
                .filter(|p| !p.handoff_found)
                .map(|p| p.cfg.name.as_str())
                .collect();
            if !bare.is_empty() {
                ui.label(
                    RichText::new(format!("No hand-off note yet: {}", bare.join(", ")))
                        .color(pal().warn_text),
                );
            }
        });
    }

    /// The box for a hand-off note a chat wrote.
    pub(super) fn paste_window(&mut self, ctx: &egui::Context) {
        let Some(b) = &mut self.paste else { return };
        let (mut save, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("home-base-paste-note"))
            .frame(
                egui::Frame::new()
                    .fill(pal().card)
                    .stroke(Stroke::new(1.0, pal().hero_edge))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.label(bold(format!("Save an update: {}", b.project), 20.0).color(pal().text));
                ui.horizontal(|ui| {
                    for (own, label) in [(false, "Paste a chat's note"), (true, "Write it myself")] {
                        let on = b.own == own;
                        let (fill, ink) = if on {
                            (pal().accent_fill, pal().accent_ink)
                        } else {
                            (pal().button, pal().text)
                        };
                        let pick = egui::Button::new(bold(label, 13.5).color(ink))
                            .fill(fill)
                            .corner_radius(CornerRadius::same(9));
                        if ui.add(pick).clicked() {
                            (b.own, b.problem) = (own, None);
                        }
                    }
                });
                ui.add_space(4.0);
                if b.own {
                    ui.label(
                        RichText::new("Three short lines, and any AI can go on from here.")
                            .color(pal().muted),
                    );
                    for (label, hint, value) in [
                        ("What is finished", "The jump works. I tested it on level one.", &mut b.did),
                        ("The one next step", "Add one coin the player can pick up.", &mut b.next),
                        ("A question (you can leave this empty)", "Should the coins make a sound?", &mut b.ask),
                    ] {
                        ui.add_space(6.0);
                        ui.label(bold(label, 13.0).color(pal().muted));
                        let r = ui.add(
                            egui::TextEdit::singleline(value)
                                .hint_text(hint)
                                .margin(Margin::symmetric(12, 8))
                                .desired_width(f32::INFINITY),
                        );
                        if r.changed() {
                            b.problem = None;
                        }
                    }
                } else {
                ui.label(
                    RichText::new("Paste the hand-off note the chat gave you. Its top lines go into the project's note, its history and the project list. The old versions are kept.")
                        .color(pal().muted),
                );
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    let r = ui.add(
                        egui::TextEdit::multiline(&mut b.text)
                            .hint_text("Ctrl+V")
                            .desired_rows(14)
                            .desired_width(f32::INFINITY),
                    );
                    if b.just_opened {
                        r.request_focus();
                        b.just_opened = false;
                    }
                    if r.changed() {
                        b.problem = None;
                    }
                });
                }
                if let Some(p) = &b.problem {
                    ui.label(RichText::new(p).color(pal().warn_text));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    save = ui
                        .add_enabled(
                            if b.own {
                                !b.did.trim().is_empty() && !b.next.trim().is_empty()
                            } else {
                                !b.text.trim().is_empty()
                            },
                            primary_button("Save it"),
                        )
                        .clicked();
                    close = ui.add(soft_button("Cancel")).clicked();
                });
            });
        // A click beside the box doesn't throw away what was pasted.
        if close
            || (modal.should_close()
                && [&b.text, &b.did, &b.next, &b.ask]
                    .iter()
                    .all(|t| t.trim().is_empty()))
        {
            self.paste = None;
            return;
        }
        if save {
            let read = if b.own {
                Ok(update::Finish {
                    who: "You".into(),
                    did: b.did.clone(),
                    next: b.next.clone(),
                    questions: Some(
                        Some(b.ask.trim().to_owned())
                            .filter(|q| !q.is_empty())
                            .into_iter()
                            .collect(),
                    ),
                    ..Default::default()
                })
            } else {
                update::from_pasted(&b.text, &b.project)
            };
            match read {
                Err(e) => b.problem = Some(e),
                Ok(f) => {
                    let project = b.project.clone();
                    self.paste = None;
                    self.in_background(ctx, move |base| {
                        update::finish(base, &project, &f)
                            .map(|_| format!("Saved the update for {project}."))
                    });
                }
            }
        }
    }

    /// The box for a new project.
    pub(super) fn add_window(&mut self, ctx: &egui::Context) {
        let Some(b) = &mut self.add else { return };
        let (mut save, mut close) = (false, false);
        egui::Modal::new(egui::Id::unique("home-base-add"))
            .frame(
                egui::Frame::new()
                    .fill(pal().card)
                    .stroke(Stroke::new(1.0, pal().hero_edge))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(bold("Add a project", 20.0).color(pal().text));
                ui.label(
                    RichText::new(
                        "Only the name is needed. Home Base makes the hand-off note for your AIs.",
                    )
                    .color(pal().muted),
                );
                ui.add_space(8.0);
                ui.label(bold("What are you making?", 13.0).color(pal().muted));
                ui.horizontal_wrapped(|ui| {
                    for k in home_base::learn::Kind::ALL {
                        let on = b.new.kind == k;
                        let (fill, ink) = if on {
                            (pal().accent_fill, pal().accent_ink)
                        } else {
                            (pal().button, pal().text)
                        };
                        let pick = egui::Button::new(bold(k.label(), 13.5).color(ink))
                            .fill(fill)
                            .corner_radius(CornerRadius::same(9));
                        if ui.add(pick).clicked() {
                            b.new.kind = k;
                        }
                    }
                });
                ui.add_space(4.0);
                let n = &mut b.new;
                for (i, (label, hint, value)) in [
                    ("Name", "Stream overlay", &mut n.name),
                    ("What it is", "One short line", &mut n.what),
                    ("Folder", r"D:\Projects\Stream overlay", &mut n.folder),
                    ("First step", "What should happen first?", &mut n.next),
                ]
                .into_iter()
                .enumerate()
                {
                    ui.label(bold(label, 13.0).color(pal().muted));
                    let r = ui.add(
                        egui::TextEdit::singleline(value)
                            .hint_text(hint)
                            .margin(Margin::symmetric(12, 8))
                            .desired_width(f32::INFINITY),
                    );
                    if i == 0 && !b.opened {
                        b.opened = true;
                        r.request_focus();
                    }
                    ui.add_space(4.0);
                }
                if let Some(p) = &b.problem {
                    ui.label(RichText::new(p).color(pal().warn_text));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    save = ui
                        .add_enabled(!b.new.name.trim().is_empty(), primary_button("Add it"))
                        .clicked();
                    close = ui.add(soft_button("Cancel")).clicked();
                });
            });
        if close {
            self.add = None;
        } else if save {
            match update::add_project(&self.base, &b.new) {
                Err(e) => b.problem = Some(e),
                Ok(name) => {
                    self.add = None;
                    self.say(format!("Added {name}."), false);
                    self.state.selected = Some(name);
                    self.refresh_again = self.loader.is_some();
                    self.start_refresh(ctx);
                }
            }
        }
    }

    /// Run something that writes notes off the window's thread.
    pub(super) fn in_background(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce(&std::path::Path) -> Result<String, String> + Send + 'static,
    ) {
        if self.job.is_some() {
            self.say(
                "Still saving the last change. Try again in a moment.".into(),
                true,
            );
            return;
        }
        let (tx, rx) = mpsc::channel();
        let base = self.base.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("home-base-save".into())
            .spawn(move || {
                let _ = tx.send(job(&base));
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => self.job = Some(rx),
            Err(e) => self.say(format!("Could not save: {e}"), true),
        }
    }

    pub(super) fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.job else { return };
        let done = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Saving stopped because of a bug. Check the project's hand-off note.".into())
            }
        };
        self.job = None;
        match done {
            Ok(t) => self.say(t, false),
            Err(e) => self.say(e, true),
        }
        self.refresh_again = self.loader.is_some();
        self.start_refresh(ctx);
    }
}

pub(super) fn entry_age(e: &Entry) -> String {
    // A line with only a date has no hour to count from.
    match e.time {
        Some(t) if e.when.len() > 10 => activity::rough_age(activity::secs_since(t)),
        _ => e.when.clone(),
    }
}

fn entry_row(ui: &mut egui::Ui, e: &Entry, n: usize) -> egui::Response {
    let inner = egui::Frame::new()
        .fill(pal().row)
        .stroke(Stroke::new(1.0, pal().edge))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                dot(ui, family_color(activity::family(&e.who)), 4.0);
                ui.label(bold(&e.project, 15.0).color(pal().text));
                ui.label(
                    RichText::new(format!("{}  ·  {}", e.who, entry_age(e)))
                        .size(12.5)
                        .color(pal().muted),
                );
            });
            ui.label(RichText::new(short(&e.did)).color(pal().text));
            if !e.next.is_empty() {
                ui.label(
                    RichText::new(format!("Next: {}", short(&e.next)))
                        .size(13.0)
                        .color(pal().muted),
                );
            }
        });
    row_response(ui, inner.response.rect, ("activity-row", n), false)
        .on_hover_text(format!("{}\n\n{}", e.when, e.did))
}

/// One project somebody is on, in the strip at the top.
fn now_card(ui: &mut egui::Ui, p: &ProjectView, width: f32, animate: bool) -> egui::Response {
    let h = &p.handoff;
    let line = |ui: &mut egui::Ui, text: RichText| {
        ui.add(egui::Label::new(text).truncate());
    };
    let inner = egui::Frame::new()
        .fill(pal().hero)
        .stroke(Stroke::new(1.0, pal().hero_edge))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            // The frame's margins and edges are on top of what is inside.
            ui.set_width(width - 26.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal(|ui| {
                    breathing_dot(ui, animate);
                    line(ui, bold(&p.cfg.name, 15.0).color(pal().text));
                });
                let since = p
                    .on_it_for()
                    .map(|s| format!("  ·  checked in {}", activity::rough_age(s)))
                    .unwrap_or_default();
                line(
                    ui,
                    RichText::new(format!("{}{since}", h.working_now))
                        .size(12.5)
                        .color(family_color(activity::family(&h.working_now))),
                );
                line(ui, RichText::new(p.step()).size(13.0).color(pal().text));
            });
        });
    let mut about = format!("{} is on it.\n{}", h.working_now, p.step());
    if !h.last_step.is_empty() {
        about.push_str(&format!("\n\nFinished before that: {}", h.last_step));
    }
    if p.slot() != p.cfg.state {
        about.push_str(&format!(
            "\n\nIt goes back to {} when nobody is on it.",
            p.cfg.state.label()
        ));
    }
    row_response(ui, inner.response.rect, ("now", &p.cfg.name), false).on_hover_text(about)
}

fn page_title(ui: &mut egui::Ui, title: &str, what: &str) {
    ui.label(bold(title, 22.0).color(pal().text));
    ui.label(RichText::new(what).color(pal().muted));
    ui.add_space(10.0);
}

pub(super) fn dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(radius * 2.0 + 2.0), Sense::hover());
    ui.painter().circle_filled(r.center(), radius, color);
}

fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(pal().row)
        .stroke(Stroke::new(1.0, pal().edge))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(13.0).color(color))
        })
        .response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_come_back_by_name() {
        for p in Page::ALL {
            assert_eq!(Page::from_label(Some(p.label())), p);
        }
        assert_eq!(Page::from_label(Some("gone")), Page::Projects);
        assert_eq!(Page::from_label(None), Page::Projects);
    }

    #[test]
    fn news_tells_who_started_finished_and_asked() {
        let base = std::env::temp_dir().join(format!("hb-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("A")).unwrap();
        std::fs::write(
            base.join("projects.toml"),
            "[[project]]\nname='A'\nfolder='A'\nstate='paused'\n",
        )
        .unwrap();
        let look = |note: &str| {
            std::fs::write(base.join("A/HANDOFF.md"), note).unwrap();
            model::load_world(&base, None, false)
        };
        let idle = look("Last worked by: ChatGPT\nWhen: 1\nLast step finished: a\n");
        let on = look(
            "Last worked by: ChatGPT\nWhen: 1\nWorking now: ChatGPT\nStep now: b\nLast step finished: a\n",
        );
        let end = look(
            "Last worked by: ChatGPT\nWhen: 2\nLast step finished: b\nOpen questions:\n- ok?\n",
        );
        assert!(
            changes(&World::default(), &on).is_empty(),
            "quiet at the start"
        );
        assert!(changes(&on, &on).is_empty());
        assert_eq!(changes(&idle, &on), vec!["ChatGPT started on A: b"]);
        assert_eq!(
            changes(&on, &end),
            vec!["ChatGPT finished on A: b", "Question for you on A: ok?"]
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn questions_count_and_finished_projects_stay_quiet() {
        let base = std::env::temp_dir().join(format!("hb-attention-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for p in ["A", "B"] {
            std::fs::create_dir_all(base.join(p)).unwrap();
            std::fs::write(
                base.join(p).join("HANDOFF.md"),
                "Next step: x\nOpen questions:\n- keep it?\n",
            )
            .unwrap();
        }
        std::fs::write(
            base.join("projects.toml"),
            "[[project]]\nname='A'\nnotes_folder='A'\nstate='waiting'\nwaiting_on='the user'\napp='no.exe'\n[[project]]\nname='B'\nnotes_folder='B'\nstate='done'\napp='no.exe'\n",
        )
        .unwrap();
        let mut w = model::load_world(&base, None, false);
        w.drives.clear();
        let a = attention(&w);
        let of = |k| a.iter().filter(|x| x.kind == k).count();
        assert_eq!((of(QUESTIONS), of(WAITING), of(CHECK)), (2, 1, 1));
        assert_eq!(a.iter().filter(|x| x.counts).count(), 3);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
