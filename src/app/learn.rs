//! The Learn page: short lessons, messages to copy, drawn examples and project layouts.

use super::*;
use eframe::egui::{Align2, Painter, Pos2, Rect, vec2};
use home_base::learn::{self, Block, Kind, Lesson};
use home_base::private;

/// The lessons, read once, and the open one.
pub(super) struct Learn {
    lessons: Vec<Lesson>,
    at: usize,
    /// Typed above the messages to copy.
    find: String,
    /// What went wrong, for the report.
    problem: String,
    /// The check for private things: the text or folder, extra words, and the answer.
    check: String,
    words: String,
    looking: Option<Receiver<private::Report>>,
    found: Option<private::Report>,
}

impl Default for Learn {
    fn default() -> Self {
        Self {
            lessons: learn::lessons(),
            at: 0,
            find: String::new(),
            problem: String::new(),
            check: String::new(),
            words: String::new(),
            looking: None,
            found: None,
        }
    }
}

impl HomeBase {
    /// The list of lessons, in the panel on the left.
    pub(super) fn lesson_list(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "LESSONS");
        egui::ScrollArea::vertical()
            .id_salt("lessons")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.spacing_mut().button_padding.y = 2.0;
                for (i, l) in self.learn.lessons.iter().enumerate() {
                    let on = i == self.learn.at;
                    let (fill, color) = if on {
                        (pal().row_selected, pal().text)
                    } else {
                        (pal().row, pal().muted)
                    };
                    let b = egui::Button::new(
                        bold(format!("{}.  {}", i + 1, l.title), 15.0).color(color),
                    )
                    .fill(fill)
                    .stroke(Stroke::new(1.0, if on { pal().accent } else { pal().edge }))
                    .corner_radius(CornerRadius::same(10))
                    .min_size(vec2(ui.available_width() - 6.0, 27.0));
                    if ui.add(b).clicked() {
                        self.learn.at = i;
                        self.page_since = Instant::now();
                    }
                }
            });
    }

    pub(super) fn lesson_at(&self) -> usize {
        self.learn.at
    }

    pub(super) fn learn_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let l = &self.learn.lessons[self.learn.at];
        let (title, blocks) = (l.title, l.blocks.clone());
        let mut next = None;
        card(ui, |ui| {
            // Long lines are hard to read, so a wide window keeps them short.
            ui.set_max_width(ui.available_width().min(900.0));
            ui.label(bold(title, 26.0).color(pal().text));
            ui.add_space(4.0);
            let mut grid: Vec<(&str, &str)> = Vec::new();
            for (i, b) in blocks.iter().enumerate() {
                if let Block::Term(w, m) = b {
                    grid.push((w, m));
                    if !matches!(blocks.get(i + 1), Some(Block::Term(..))) {
                        terms(ui, i, &grid);
                        grid.clear();
                    }
                    continue;
                }
                match b {
                    Block::Prompts => self.prompt_library(ui, actions),
                    Block::Rules => self.rules_box(ui, actions),
                    Block::Private => self.private_box(ui),
                    Block::Report => self.report_box(ui, actions),
                    _ => block(ui, b, actions),
                }
            }
            ui.add_space(12.0);
            if let Some(n) = self.learn.lessons.get(self.learn.at + 1)
                && ui
                    .add(primary_button(&format!("Next: {}", n.title)))
                    .clicked()
            {
                next = Some(self.learn.at + 1);
            }
        });
        if let Some(n) = next {
            self.learn.at = n;
            self.page_since = Instant::now();
        }
    }

    /// Open the Help lesson.
    pub(super) fn open_help(&mut self) {
        let help = |l: &Lesson| l.title == "Help";
        if let Some(i) = self.learn.lessons.iter().position(help) {
            self.learn.at = i;
        }
        self.go_to(Page::Learn);
    }

    fn prompt_library(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        field(
            ui,
            &mut self.learn.find,
            "Search the messages, like: picture",
        );
        let want = self.learn.find.trim().to_lowercase();
        let mut any = false;
        for l in &self.learn.lessons {
            let mut titled = false;
            for b in &l.blocks {
                let Block::Prompt(name, text) = b else {
                    continue;
                };
                let hit = want.is_empty()
                    || [l.title, name, text]
                        .iter()
                        .any(|t| t.to_lowercase().contains(&want));
                if !hit {
                    continue;
                }
                any = true;
                if !titled {
                    titled = true;
                    ui.add_space(10.0);
                    ui.label(bold(l.title, 18.0).color(pal().accent));
                }
                copy_box(ui, name, text, actions);
            }
        }
        if !any {
            ui.label(RichText::new("No message with that word.").color(pal().muted));
        }
    }

    /// Where the rules files are, for this PC and the picked project.
    fn rules_box(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let p = self
            .state
            .selected
            .as_deref()
            .and_then(|n| self.project(n))
            .cloned();
        panel(ui, |ui| {
            ui.label(bold("Your rules files", 16.0).color(pal().text));
            ui.label(
                RichText::new("Claude Code reads CLAUDE.md. Codex and most others read AGENTS.md.")
                    .size(14.0)
                    .color(pal().muted),
            );
            ui.add_space(6.0);
            for (who, dir, file) in [
                ("Claude Code, every project", ".claude", "CLAUDE.md"),
                ("Codex, every project", ".codex", "AGENTS.md"),
            ] {
                let path = home.as_ref().map(|h| h.join(dir).join(file));
                let shown = format!("your user folder\\{dir}\\{file}");
                rule_row(ui, who, &shown, path, actions);
            }
            let Some(p) = p else {
                ui.label(
                    RichText::new("Add a project to see its own rules files here.")
                        .color(pal().muted),
                );
                return;
            };
            let Some(f) = p.folder.path.clone().filter(|_| p.folder.found) else {
                ui.label(
                    RichText::new(format!("{} has no project folder yet.", p.cfg.name))
                        .color(pal().muted),
                );
                return;
            };
            let mut missing = false;
            for file in ["CLAUDE.md", "AGENTS.md"] {
                let path = f.join(file);
                missing |= !path.exists();
                rule_row(ui, &p.cfg.name, file, Some(path), actions);
            }
            if missing {
                ui.add_space(4.0);
                let b = ui
                    .add(primary_button("Make the missing ones"))
                    .on_hover_text("Short starting rules that point to this project's notes. A file that is there stays as it is.");
                if b.clicked() {
                    actions.push(Action::MakeRules(p.cfg.name.clone()));
                }
            }
        });
    }

    fn private_box(&mut self, ui: &mut egui::Ui) {
        let l = &mut self.learn;
        if let Some(rx) = &l.looking {
            match rx.try_recv() {
                Ok(r) => (l.found, l.looking) = (Some(r), None),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => l.looking = None,
            }
        }
        panel(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("private-text")
                .max_height(150.0)
                .show(ui, |ui| {
                    let r = ui.add(
                        egui::TextEdit::multiline(&mut l.check)
                            .hint_text("Paste text here, or the path of one folder")
                            .desired_rows(5)
                            .desired_width(f32::INFINITY),
                    );
                    if r.changed() {
                        l.found = None;
                    }
                });
            field(
                ui,
                &mut l.words,
                "Your own words to look for, like your full name (with commas between)",
            );
            ui.horizontal(|ui| {
                let ready = !l.check.trim().is_empty() && l.looking.is_none();
                if ui.add_enabled(ready, primary_button("Check it")).clicked() {
                    let words = private::words(&l.words);
                    let (tx, rx) = mpsc::channel();
                    let (text, ctx) = (l.check.clone(), ui.ctx().clone());
                    l.found = None;
                    let run = std::thread::Builder::new().spawn(move || {
                        let dir = PathBuf::from(text.trim().trim_matches('"'));
                        let r = if dir.is_absolute() && dir.is_dir() {
                            private::check_folder(&dir, &words)
                        } else {
                            private::Report {
                                found: private::check_text(&text, "", &words),
                                ..Default::default()
                            }
                        };
                        let _ = tx.send(r);
                        ctx.request_repaint();
                    });
                    l.looking = run.is_ok().then_some(rx);
                }
                if l.looking.is_some() {
                    ui.label(RichText::new("Looking…").color(pal().muted));
                }
            });
            let Some(r) = &l.found else { return };
            ui.add_space(6.0);
            let mut head = if r.found.is_empty() {
                "Nothing private found.".to_owned()
            } else {
                format!("{} to look at:", r.found.len())
            };
            if r.files + r.skipped > 0 {
                head.push_str(&format!(" {} files read", r.files));
                if r.skipped > 0 {
                    head.push_str(&format!(
                        ", {} not read (pictures, programs, very big files)",
                        r.skipped
                    ));
                }
                head.push('.');
            }
            if r.cut {
                head.push_str(" There was more than fits, so check the rest after fixing these.");
            }
            let c = if r.found.is_empty() {
                pal().good
            } else {
                pal().warn_text
            };
            ui.label(bold(head, 15.0).color(c));
            for f in r.found.iter().take(60) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(bold(f.what, 14.0).color(pal().text));
                    ui.label(RichText::new(&f.bit).monospace().color(pal().accent));
                    ui.label(RichText::new(&f.place).size(13.5).color(pal().muted));
                });
            }
            if r.found.len() > 60 {
                ui.label(
                    RichText::new(format!("and {} more", r.found.len() - 60)).color(pal().muted),
                );
            }
            ui.label(
                RichText::new("It can miss things. Read it yourself too before you share it.")
                    .size(13.5)
                    .color(pal().muted),
            );
        });
    }

    fn report_box(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        panel(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.learn.problem)
                    .hint_text("What did you press, what happened, and what should have happened?")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(4.0);
            if ui
                .add(primary_button("Copy the report for my AI"))
                .clicked()
            {
                actions.push(Action::CopyReport(self.learn.problem.clone()));
            }
        });
    }

    /// What an AI needs to look for a problem in Home Base, without names or folders.
    pub(super) fn problem_report(&self, what: &str) -> String {
        let clean = |s: &str| {
            let mut s = s.replace(&self.base.display().to_string(), "[Home Base folder]");
            for (var, name) in [("USERPROFILE", "[my user folder]"), ("USERNAME", "[me]")] {
                if let Ok(v) = std::env::var(var)
                    && v.len() > 2
                {
                    s = s.replace(&v, name);
                }
            }
            for p in &self.world.projects {
                s = s.replace(&p.cfg.name, "[a project]");
            }
            s
        };
        let what = if what.trim().is_empty() {
            "[what I pressed, what happened, what should have happened]".to_owned()
        } else {
            clean(what.trim())
        };
        let list = self
            .world
            .list_error
            .as_deref()
            .map_or("read without mistakes".into(), clean);
        let last = self.last_error.as_deref().map_or("none".into(), clean);
        format!(
            "Something is wrong in Home Base, a Windows app that keeps my project notes. Help me find out why.\n\nWhat happened: {what}\n\nWhat the app knows:\n- Version: {}\n- Page: {}, theme: {}\n- Projects in the list: {}\n- Project list (projects.toml): {list}\n- Can save in its own folder: {}\n- Last error it showed: {last}\n\nFirst tell me the most likely cause in plain words. Then give me one safe thing to try, and wait for my answer. Don't delete or overwrite my notes; old versions are in the \"backups\" folder. If it looks like a bug in the app itself, write a short report I can post, without names, folders or keys.",
            env!("CARGO_PKG_VERSION"),
            self.page.label(),
            pal().name,
            self.world.projects.len(),
            if self.folder_writable { "yes" } else { "no" },
        )
    }
}

fn panel(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(pal().row)
        .stroke(Stroke::new(1.0, pal().edge))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(4.0);
}

fn field(ui: &mut egui::Ui, value: &mut String, hint: &str) {
    ui.add_space(4.0);
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .margin(Margin::symmetric(12, 8))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);
}

fn rule_row(
    ui: &mut egui::Ui,
    who: &str,
    shown: &str,
    path: Option<PathBuf>,
    actions: &mut Vec<Action>,
) {
    let there = path.as_ref().is_some_and(|p| p.is_file());
    ui.horizontal(|ui| {
        dot(ui, if there { pal().good } else { pal().paused }, 4.0);
        ui.label(bold(who, 14.5).color(pal().text));
        ui.label(RichText::new(shown).size(13.5).color(pal().muted));
        if there {
            if ui.small_button("Open").clicked()
                && let Some(p) = path
            {
                actions.push(Action::Open(p));
            }
        } else {
            ui.label(RichText::new("not there yet").size(13.5).color(pal().muted));
        }
    });
}

fn block(ui: &mut egui::Ui, b: &Block, actions: &mut Vec<Action>) {
    match b {
        Block::Heading(t) => {
            ui.add_space(12.0);
            ui.label(bold(*t, 18.0).color(pal().accent));
        }
        Block::Text(t) => rich(ui, t),
        Block::Bullet(t) => {
            ui.horizontal_top(|ui| {
                ui.label(bold("•", 15.0).color(pal().accent));
                ui.vertical(|ui| rich(ui, t));
            });
        }
        Block::Tip(t) => {
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(pal().info_bg)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    rich(ui, t);
                });
        }
        Block::Term(..) | Block::Prompts | Block::Rules | Block::Private | Block::Report => {}
        Block::Sample => {
            ui.add_space(4.0);
            if ui.add(primary_button("Open the sample project")).clicked() {
                actions.push(Action::AddSample);
            }
        }
        Block::Guide => {
            ui.add_space(4.0);
            if ui.add(primary_button("Take the quick tour")).clicked() {
                actions.push(Action::ShowGuide);
            }
        }
        Block::Prompt(name, text) => copy_box(ui, name, text, actions),
        Block::Picture(name) => picture(ui, name),
        Block::Layout(k) => layout_box(ui, *k, actions),
        Block::LocalAi => {
            for (i, (title, what, copy)) in learn::LOCAL_AI.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    chip(ui, &(i + 1).to_string(), pal().accent);
                    ui.vertical(|ui| {
                        ui.label(bold(*title, 16.0).color(pal().text));
                        rich(ui, what);
                        if !copy.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(*copy).monospace().color(pal().accent));
                                if ui.small_button("Copy").clicked() {
                                    actions.push(Action::CopyText((*copy).to_owned()));
                                }
                            });
                        }
                    });
                });
                ui.add_space(4.0);
            }
        }
    }
}

/// Text with **bold** words in it. Words the lessons explain are underlined, and show what
/// they mean when the mouse is on them.
fn rich(ui: &mut egui::Ui, text: &str) {
    let mut job = egui::text::LayoutJob::default();
    let known = learn::known_words(text);
    let mut meant: Vec<(std::ops::Range<usize>, &'static str)> = Vec::new();
    let mut from = 0;
    for (i, part) in text.split("**").enumerate() {
        let (family, color) = if i % 2 == 1 {
            (egui::FontFamily::Name("bold".into()), pal().text)
        } else {
            (
                egui::FontFamily::Proportional,
                pal().text.gamma_multiply(0.88),
            )
        };
        let format = egui::TextFormat {
            font_id: FontId::new(15.5, family),
            color,
            line_height: Some(22.0),
            ..Default::default()
        };
        let end = from + part.len();
        let mut at = from;
        for (r, m) in known
            .iter()
            .filter(|(r, _)| r.start >= from && r.end <= end)
        {
            job.append(&text[at..r.start], 0.0, format.clone());
            let line = egui::TextFormat {
                underline: Stroke::new(1.0, pal().accent.gamma_multiply(0.55)),
                ..format.clone()
            };
            let first = job.text.chars().count();
            job.append(&text[r.clone()], 0.0, line);
            meant.push((first..job.text.chars().count(), m));
            at = r.end;
        }
        job.append(&text[at..end], 0.0, format);
        from = end + 2;
    }
    job.wrap.max_width = ui.available_width();
    let r = ui.add(egui::Label::new(job.clone()).wrap());
    if meant.is_empty() {
        return;
    }
    if let Some(p) = r.hover_pos() {
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let at: usize = g.cursor_from_pos(p - r.rect.min).index.into();
        if let Some((_, m)) = meant.iter().find(|(r, _)| r.contains(&at)) {
            r.on_hover_text_at_pointer(*m);
        }
    }
}

fn terms(ui: &mut egui::Ui, id: usize, rows: &[(&str, &str)]) {
    ui.add_space(4.0);
    let word = 190.0_f32.min(ui.available_width() * 0.32);
    for (i, (w, m)) in rows.iter().enumerate() {
        egui::Frame::new()
            .fill(if i % 2 == 0 {
                pal().row
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.push_id((id, i), |ui| {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui(vec2(word, 0.0), |ui| {
                            ui.set_width(word);
                            ui.add(egui::Label::new(bold(*w, 15.0).color(pal().accent)).wrap());
                        });
                        ui.vertical(|ui| rich(ui, m));
                    });
                });
            });
    }
}

fn copy_box(ui: &mut egui::Ui, name: &str, text: &str, actions: &mut Vec<Action>) {
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(pal().input)
        .stroke(Stroke::new(1.0, pal().edge))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(bold(name, 14.0).color(pal().muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(soft_button("Copy")).clicked() {
                        actions.push(Action::CopyText(text.to_owned()));
                    }
                });
            });
            ui.add(egui::Label::new(RichText::new(text).size(14.5).color(pal().text)).wrap());
        });
}

fn layout_box(ui: &mut egui::Ui, k: Kind, actions: &mut Vec<Action>) {
    egui::Frame::new()
        .fill(pal().input)
        .stroke(Stroke::new(1.0, pal().edge))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let row = |ui: &mut egui::Ui, name: &str, what: &str, color: Color32| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 14.0), egui::Sense::hover());
                    if color == pal().waiting {
                        // A folder: a tab and a body.
                        let tab = Rect::from_min_size(r.min, vec2(7.0, 4.0));
                        ui.painter().rect_filled(tab, 1.0, color);
                        let body = Rect::from_min_max(r.min + vec2(0.0, 2.0), r.max);
                        ui.painter().rect_filled(body, 2.0, color);
                    } else {
                        ui.painter()
                            .rect_filled(r.shrink2(vec2(2.0, 0.0)), 2.0, color);
                    }
                    ui.label(bold(name, 14.5).color(pal().text));
                    ui.label(RichText::new(what).size(14.0).color(pal().muted));
                });
            };
            for (name, what) in k.folders() {
                row(ui, name, what, pal().waiting);
            }
            row(ui, "HANDOFF.md", "where you stopped", pal().accent);
            for (name, what, _) in k.notes() {
                row(ui, name, what, pal().accent);
            }
            ui.add_space(6.0);
            let text = format!("Start a {} project", k.label().to_lowercase());
            if ui.add(primary_button(&text)).clicked() {
                actions.push(Action::AddKind(k));
            }
        });
    ui.add_space(4.0);
}

// ---------------------------------------------------------------------------
// The drawn pictures. All sizes are for a picture of W by its own height, scaled to fit.

const W: f32 = 820.0;

struct Pen<'a> {
    p: &'a Painter,
    o: Pos2,
    k: f32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.o + vec2(x, y) * self.k
    }
    fn area(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(w, h) * self.k)
    }
    fn fill(&self, a: [f32; 4], round: f32, c: Color32) {
        self.p
            .rect_filled(self.area(a[0], a[1], a[2], a[3]), round * self.k, c);
    }
    fn frame(&self, a: [f32; 4], round: f32, fill: Color32, line: Color32) {
        self.p.rect(
            self.area(a[0], a[1], a[2], a[3]),
            round * self.k,
            fill,
            Stroke::new(1.5, line),
            egui::StrokeKind::Inside,
        );
    }
    fn text(&self, x: f32, y: f32, size: f32, t: &str, c: Color32, strong: bool) {
        self.put(x, y, size, t, c, strong, Align2::LEFT_TOP);
    }
    fn mid(&self, x: f32, y: f32, size: f32, t: &str, c: Color32) {
        self.put(x, y, size, t, c, true, Align2::CENTER_CENTER);
    }
    #[allow(clippy::too_many_arguments)]
    fn put(&self, x: f32, y: f32, size: f32, t: &str, c: Color32, strong: bool, a: Align2) {
        let family = if strong {
            egui::FontFamily::Name("bold".into())
        } else {
            egui::FontFamily::Proportional
        };
        self.p
            .text(self.at(x, y), a, t, FontId::new(size * self.k, family), c);
    }
    fn arrow(&self, a: (f32, f32), b: (f32, f32), c: Color32) {
        let (a, b) = (self.at(a.0, a.1), self.at(b.0, b.1));
        self.p.arrow(a, b - a, Stroke::new(2.0 * self.k, c));
    }
    /// A box with a title and a line under it.
    fn node(&self, a: [f32; 4], title: &str, what: &str, c: Color32) {
        self.frame(a, 12.0, pal().card, c);
        let x = a[0] + a[2] / 2.0;
        if what.is_empty() {
            self.mid(x, a[1] + a[3] / 2.0, 16.0, title, pal().text);
        } else {
            self.mid(x, a[1] + a[3] / 2.0 - 11.0, 16.0, title, pal().text);
            let y = a[1] + a[3] / 2.0 + 12.0;
            self.put(x, y, 12.5, what, pal().muted, false, Align2::CENTER_CENTER);
        }
    }
}

fn picture(ui: &mut egui::Ui, name: &str) {
    let (h, draw): (f32, fn(&Pen)) = match name {
        "loop" => (150.0, pic_loop),
        "goal" => (150.0, pic_goal),
        "compare" => (190.0, pic_compare),
        "sketch" => (290.0, pic_sketch),
        "chatcode" => (190.0, pic_chatcode),
        "swarm" => (230.0, pic_swarm),
        "localai" => (190.0, pic_localai),
        "context" => (190.0, pic_context),
        _ => return,
    };
    ui.add_space(6.0);
    let k = (ui.available_width() / W).min(1.15);
    let (r, _) = ui.allocate_exact_size(vec2(W, h) * k, egui::Sense::hover());
    let p = ui.painter_at(r);
    let pen = Pen { p: &p, o: r.min, k };
    pen.frame([0.0, 0.0, W, h], 14.0, pal().input, pal().edge);
    draw(&pen);
    ui.add_space(6.0);
}

fn pic_loop(d: &Pen) {
    let c = pal().accent;
    for (i, (t, w)) in [
        ("Your goal", "one clear line"),
        ("The AI", "does one step"),
        ("You look", "open it, try it"),
        ("The note", "where you stopped"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 26.0 + i as f32 * 200.0;
        d.node([x, 30.0, 168.0, 66.0], t, w, c);
        if i < 3 {
            d.arrow((x + 171.0, 63.0), (x + 197.0, 63.0), c);
        }
    }
    let g = pal().waiting;
    d.p.line_segment(
        [d.at(710.0, 98.0), d.at(710.0, 122.0)],
        Stroke::new(2.0 * d.k, g),
    );
    d.p.line_segment(
        [d.at(710.0, 122.0), d.at(310.0, 122.0)],
        Stroke::new(2.0 * d.k, g),
    );
    d.arrow((310.0, 122.0), (310.0, 99.0), g);
    d.mid(
        510.0,
        135.0,
        12.5,
        "the next step, today or next week, with any AI",
        g,
    );
}

fn pic_goal(d: &Pen) {
    for (i, (t, a, b, c)) in [
        ("Goal", "what you want", "at the end", pal().accent),
        ("Facts", "what it has", "to know", pal().active),
        ("Limits", "what must", "not change", pal().waiting),
        ("Done when", "how you", "will check it", pal().idea),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 26.0 + i as f32 * 196.0;
        d.frame([x, 26.0, 180.0, 98.0], 12.0, pal().card, c);
        d.fill([x, 40.0, 4.0, 70.0], 2.0, c);
        d.text(x + 18.0, 38.0, 19.0, t, pal().text, true);
        d.text(x + 18.0, 70.0, 14.0, a, pal().muted, false);
        d.text(x + 18.0, 90.0, 14.0, b, pal().muted, false);
    }
}

fn pic_compare(d: &Pen) {
    let bad = pal().warn_text;
    d.frame(
        [20.0, 20.0, 300.0, 150.0],
        12.0,
        pal().card,
        pal().warn_edge,
    );
    d.text(38.0, 34.0, 14.0, "HARD TO HELP", bad, true);
    d.text(
        38.0,
        66.0,
        17.0,
        "\"Make me a cool game.\"",
        pal().text,
        false,
    );
    d.text(
        38.0,
        110.0,
        13.5,
        "What kind? For who? On what?",
        pal().muted,
        false,
    );
    d.text(
        38.0,
        130.0,
        13.5,
        "The AI has to guess all of it.",
        pal().muted,
        false,
    );
    d.frame([340.0, 20.0, 460.0, 150.0], 12.0, pal().card, pal().accent);
    d.text(358.0, 34.0, 14.0, "EASY TO HELP", pal().accent, true);
    for (i, t) in [
        "\"A small jumping game for my son, in the browser.",
        "One level, big buttons, a frog that eats flies.",
        "No text to read and nothing scary.",
        "It is done when he can finish it by himself.\"",
    ]
    .into_iter()
    .enumerate()
    {
        d.text(358.0, 62.0 + i as f32 * 24.0, 16.0, t, pal().text, false);
    }
}

fn number(d: &Pen, x: f32, y: f32, n: &str) {
    d.p.circle_filled(d.at(x, y), 11.0 * d.k, pal().waiting);
    d.mid(x, y, 13.0, n, pal().bg);
}

fn pic_sketch(d: &Pen) {
    // Left: the rough sketch.
    let line = Stroke::new(2.0 * d.k, pal().text);
    d.text(24.0, 14.0, 14.0, "YOUR SKETCH", pal().muted, true);
    d.frame([24.0, 38.0, 330.0, 186.0], 3.0, pal().card, pal().text);
    d.p.line_segment([d.at(26.0, 192.0), d.at(352.0, 188.0)], line);
    d.p.circle_stroke(d.at(96.0, 146.0), 11.0 * d.k, line);
    for (a, b) in [
        ((96.0, 157.0), (97.0, 176.0)),
        ((97.0, 176.0), (88.0, 190.0)),
        ((97.0, 176.0), (107.0, 190.0)),
        ((82.0, 166.0), (112.0, 164.0)),
        ((180.0, 146.0), (250.0, 144.0)),
        ((250.0, 144.0), (251.0, 156.0)),
        ((251.0, 156.0), (181.0, 158.0)),
        ((181.0, 158.0), (180.0, 146.0)),
        ((300.0, 188.0), (301.0, 130.0)),
        ((301.0, 130.0), (328.0, 141.0)),
        ((328.0, 141.0), (301.0, 151.0)),
        ((36.0, 54.0), (104.0, 53.0)),
        ((104.0, 53.0), (104.0, 64.0)),
        ((104.0, 64.0), (36.0, 65.0)),
        ((36.0, 65.0), (36.0, 54.0)),
    ] {
        d.p.line_segment([d.at(a.0, a.1), d.at(b.0, b.1)], line);
    }
    d.p.circle_stroke(d.at(214.0, 128.0), 7.0 * d.k, line);
    for (x, y, n) in [
        (126.0, 134.0, "1"),
        (122.0, 59.0, "2"),
        (236.0, 122.0, "3"),
        (338.0, 118.0, "4"),
    ] {
        number(d, x, y, n);
    }
    d.arrow((364.0, 130.0), (406.0, 130.0), pal().accent);
    // Right: what comes back.
    d.text(
        418.0,
        14.0,
        14.0,
        "WHAT YOU CAN GET BACK",
        pal().muted,
        true,
    );
    let c = Color32::from_rgb;
    d.fill([418.0, 38.0, 378.0, 186.0], 6.0, c(38, 44, 92));
    d.p.circle_filled(d.at(720.0, 82.0), 26.0 * d.k, c(255, 214, 130));
    for (x, w, h) in [
        (418.0, 90.0, 60.0),
        (520.0, 120.0, 84.0),
        (660.0, 136.0, 52.0),
    ] {
        d.fill([x, 188.0 - h, w, h], 4.0, c(58, 62, 122));
    }
    d.fill([418.0, 186.0, 378.0, 38.0], 0.0, c(46, 150, 92));
    d.fill([418.0, 186.0, 378.0, 8.0], 0.0, c(110, 214, 122));
    d.fill([492.0, 146.0, 22.0, 26.0], 5.0, c(255, 120, 92));
    d.p.circle_filled(d.at(503.0, 138.0), 11.0 * d.k, c(255, 214, 178));
    d.fill([494.0, 172.0, 7.0, 14.0], 2.0, c(60, 60, 90));
    d.fill([505.0, 172.0, 7.0, 14.0], 2.0, c(60, 60, 90));
    d.fill([590.0, 144.0, 84.0, 13.0], 4.0, c(196, 142, 92));
    d.p.circle_filled(d.at(632.0, 128.0), 8.0 * d.k, c(255, 210, 60));
    d.fill([752.0, 128.0, 4.0, 58.0], 1.0, c(230, 230, 240));
    d.fill([756.0, 130.0, 26.0, 17.0], 2.0, c(255, 92, 120));
    d.fill([432.0, 52.0, 88.0, 12.0], 6.0, c(24, 26, 56));
    d.fill([432.0, 52.0, 62.0, 12.0], 6.0, c(255, 92, 120));
    d.text(
        24.0,
        238.0,
        14.5,
        "\"1 is the player. 2 is the health bar. 3 is a coin on a step. 4 is the finish flag.",
        pal().text,
        false,
    );
    d.text(
        24.0,
        259.0,
        14.5,
        "Keep the layout. Ignore my drawing style. Night sky, warm colors, soft shapes.\"",
        pal().text,
        false,
    );
}

fn pic_chatcode(d: &Pen) {
    for (x, title, c, items) in [
        (
            24.0,
            "Chat",
            pal().idea,
            [
                "Ideas, plans, writing",
                "Sees what you paste or upload",
                "Gives you text to use",
            ],
        ),
        (
            424.0,
            "Code chat",
            pal().accent,
            [
                "Building and fixing",
                "Opens the files in a folder",
                "Changes, runs and tests them",
            ],
        ),
    ] {
        d.frame([x, 22.0, 372.0, 146.0], 12.0, pal().card, c);
        d.text(x + 20.0, 36.0, 21.0, title, c, true);
        for (i, t) in items.into_iter().enumerate() {
            let y = 74.0 + i as f32 * 28.0;
            d.p.circle_filled(d.at(x + 26.0, y + 9.0), 4.0 * d.k, c);
            d.text(x + 42.0, y, 15.5, t, pal().text, false);
        }
    }
}

fn pic_swarm(d: &Pen) {
    let (a, w) = (pal().accent, pal().waiting);
    d.node([24.0, 84.0, 130.0, 62.0], "You", "one goal", w);
    d.arrow((157.0, 115.0), (207.0, 115.0), w);
    d.node(
        [212.0, 78.0, 160.0, 74.0],
        "Lead agent",
        "splits the work",
        a,
    );
    for (i, (t, s)) in [
        ("Helper 1", "pictures"),
        ("Helper 2", "sounds"),
        ("Helper 3", "menus"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 18.0 + i as f32 * 70.0;
        d.arrow((375.0, 115.0), (437.0, y + 28.0), a);
        d.node([442.0, y, 140.0, 56.0], t, s, pal().active);
        d.arrow((585.0, y + 28.0), (647.0, 115.0), a);
    }
    d.node(
        [652.0, 78.0, 146.0, 74.0],
        "Checked",
        "joined and tested",
        w,
    );
}

fn pic_context(d: &Pen) {
    let (a, w) = (pal().accent, pal().waiting);
    d.text(246.0, 16.0, 14.0, "WHAT THE AI CAN STILL SEE", a, true);
    d.frame([246.0, 40.0, 548.0, 96.0], 12.0, pal().hero, a);
    let faded = pal().muted.gamma_multiply(0.55);
    for (x, m, s) in [
        (20.0, "Message 1", "the goal"),
        (130.0, "Message 2", "the plan"),
    ] {
        d.frame([x, 56.0, 100.0, 64.0], 10.0, pal().input, pal().edge);
        d.mid(x + 50.0, 78.0, 14.0, m, faded);
        d.mid(x + 50.0, 100.0, 12.5, s, faded);
    }
    for (x, m, s) in [
        (262.0, "Message 40", "a fix"),
        (440.0, "Message 41", "a long file"),
        (618.0, "Message 42", "your question"),
    ] {
        d.node([x, 56.0, 160.0, 64.0], m, s, pal().active);
    }
    d.text(24.0, 150.0, 14.0, "Old messages drop out.", w, true);
    d.text(
        246.0,
        150.0,
        14.0,
        "Your notes don't. A new chat reads them first.",
        pal().text,
        false,
    );
}

fn pic_localai(d: &Pen) {
    let (a, w) = (pal().accent, pal().waiting);
    d.frame(
        [170.0, 16.0, 480.0, 158.0],
        14.0,
        pal().hero,
        pal().hero_edge,
    );
    d.text(188.0, 26.0, 13.0, "YOUR PC. NOTHING LEAVES IT.", a, true);
    d.node([16.0, 70.0, 124.0, 62.0], "Question", "from you", w);
    d.arrow((143.0, 101.0), (187.0, 101.0), w);
    d.node(
        [192.0, 66.0, 130.0, 70.0],
        "Look it up",
        "the right pieces",
        a,
    );
    d.arrow((325.0, 101.0), (345.0, 101.0), a);
    d.node(
        [350.0, 66.0, 130.0, 70.0],
        "Your notes",
        "plain text files",
        w,
    );
    d.arrow((483.0, 101.0), (503.0, 101.0), a);
    d.node(
        [508.0, 66.0, 126.0, 70.0],
        "Local AI",
        "writes the answer",
        a,
    );
    d.arrow((637.0, 101.0), (677.0, 101.0), w);
    d.node([682.0, 70.0, 122.0, 62.0], "Answer", "with the note", w);
}
