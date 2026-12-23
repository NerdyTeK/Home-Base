//! The quick tour: a few cards that point at the parts of the window. Shown the first
//! time, and again from Help.

use super::*;
use eframe::egui::{Order, Rect, pos2, vec2};

/// Where the parts the tour points at were drawn last.
#[derive(Default)]
pub(super) struct Spots {
    pub add: Option<Rect>,
    pub now: Option<Rect>,
    pub help: Option<Rect>,
    /// One per tab, in the order of `Page::ALL`.
    pub tabs: Vec<Rect>,
}

const STEPS: usize = 6;

impl HomeBase {
    pub(super) fn guide_open(&self) -> bool {
        self.guide.is_some()
    }

    fn guide_step(&self, i: usize) -> (&'static str, &'static str, Option<Rect>) {
        let tab = |p: Page| {
            let i = Page::ALL.iter().position(|x| *x == p)?;
            self.spots.tabs.get(i).copied()
        };
        match i {
            0 => (
                "Welcome! Want a quick tour?",
                "Six short cards show you where everything is. It takes less than a minute, and you can skip it.",
                None,
            ),
            1 => (
                "Add a project",
                "Say what you're making: a game, a program, a website or videos. Home Base makes the notes for it.",
                self.spots.add,
            ),
            2 => (
                "Connect your AIs",
                "On the AIs tab, copy the start text and paste it into Claude or ChatGPT. That's all it takes.",
                tab(Page::Ais),
            ),
            3 => (
                "See who's on what",
                "When an AI starts, it shows up here with the exact step, in about two seconds.",
                self.spots.now,
            ),
            4 => (
                "For you",
                "Questions from every AI wait here, so nothing gets lost in a chat. Activity shows what they finished.",
                tab(Page::ForYou),
            ),
            _ => (
                "Learn and Help",
                "New to AI? Learn has short lessons and messages to copy. Stuck? Press Help, or F1.",
                match (tab(Page::Learn), self.spots.help) {
                    (Some(a), Some(b)) if b.left() - a.right() < 60.0 => Some(a.union(b)),
                    (a, b) => a.or(b),
                },
            ),
        }
    }

    pub(super) fn guide_window(&mut self, ctx: &egui::Context) {
        let Some(at) = self.guide else { return };
        let (title, text, spot) = self.guide_step(at);
        let full = ctx.content_rect();
        let (mut to, mut done) = (at, false);
        egui::Area::new(egui::Id::unique("home-base-guide"))
            .order(Order::Foreground)
            .fixed_pos(full.min)
            .show(ctx, |ui| {
                // Takes every click, so nothing behind the tour is pressed by accident.
                ui.allocate_rect(full, Sense::click_and_drag());
                let dim = Color32::from_black_alpha(165);
                let hole = spot.map(|r| r.expand(6.0).intersect(full));
                let p = ui.painter();
                match hole {
                    Some(h) => {
                        for r in [
                            Rect::from_min_max(full.min, pos2(full.right(), h.top())),
                            Rect::from_min_max(pos2(full.left(), h.bottom()), full.max),
                            Rect::from_min_max(pos2(full.left(), h.top()), h.left_bottom()),
                            Rect::from_min_max(h.right_top(), pos2(full.right(), h.bottom())),
                        ] {
                            p.rect_filled(r, 0.0, dim);
                        }
                        p.rect_stroke(
                            h,
                            CornerRadius::same(12),
                            Stroke::new(2.5, pal().accent),
                            egui::StrokeKind::Outside,
                        );
                    }
                    None => {
                        p.rect_filled(full, 0.0, dim);
                    }
                }
                let size = vec2(440.0_f32.min(full.width() - 40.0), 190.0);
                let min = match hole {
                    Some(h) => {
                        let x = (h.center().x - size.x / 2.0)
                            .clamp(full.left() + 20.0, full.right() - size.x - 20.0);
                        pos2(x, (h.bottom() + 18.0).min(full.bottom() - size.y - 20.0))
                    }
                    None => full.center() - size / 2.0,
                };
                let area = egui::UiBuilder::new().max_rect(Rect::from_min_size(min, size));
                ui.scope_builder(area, |ui| {
                    egui::Frame::new()
                        .fill(pal().card)
                        .stroke(Stroke::new(1.0, pal().hero_edge))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::same(20))
                        .show(ui, |ui| {
                            ui.set_width(size.x - 42.0);
                            ui.label(bold(title, 20.0).color(pal().text));
                            ui.add_space(2.0);
                            ui.label(RichText::new(text).size(15.5).color(pal().muted));
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                let (yes, no) = match at {
                                    0 => ("Show me", "Skip"),
                                    x if x + 1 == STEPS => ("Done", "Back"),
                                    _ => ("Next", "Back"),
                                };
                                if ui.add(primary_button(yes)).clicked() {
                                    to = at + 1;
                                }
                                if ui.add(soft_button(no)).clicked() {
                                    (to, done) = (at.saturating_sub(1), at == 0);
                                }
                                if at > 0 && at + 1 < STEPS && ui.add(soft_button("Skip")).clicked()
                                {
                                    done = true;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        for i in (0..STEPS).rev() {
                                            let c = if i == at { pal().accent } else { pal().edge };
                                            dot(ui, c, 4.0);
                                        }
                                    },
                                );
                            });
                        });
                });
            });
        use egui::{Key, Modifiers};
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                done = true;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                to = at + 1;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                to = at.saturating_sub(1);
            }
        });
        if done || to >= STEPS {
            self.guide = None;
            self.state.guide_seen = true;
            self.save_state();
        } else {
            self.guide = Some(to);
        }
    }
}

/// The theme button: a small menu with every look and its colors.
pub(super) fn theme_menu(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.menu_button(
        RichText::new(format!("Theme: {}", pal().name)).color(pal().text),
        |ui| {
            ui.set_width(190.0);
            for t in theme::ALL {
                let on = t.name == pal().name;
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                if on || resp.hovered() {
                    let c = if on {
                        pal().row_selected
                    } else {
                        pal().button_hover
                    };
                    ui.painter().rect_filled(r, CornerRadius::same(8), c);
                }
                // A small window in that look: background, card and accent.
                let s = Rect::from_min_size(r.min + vec2(8.0, 6.0), vec2(34.0, 16.0));
                let p = ui.painter();
                p.rect(
                    s,
                    4.0,
                    t.bg_glow,
                    Stroke::new(1.0, t.hero_edge),
                    egui::StrokeKind::Outside,
                );
                p.rect_filled(
                    Rect::from_min_size(s.min + vec2(3.0, 3.0), vec2(16.0, 10.0)),
                    2.0,
                    t.row_selected,
                );
                p.circle_filled(s.min + vec2(26.5, 8.0), 4.0, t.accent_fill);
                p.text(
                    pos2(s.right() + 12.0, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    t.name,
                    FontId::new(15.0, egui::FontFamily::Name("bold".into())),
                    pal().text,
                );
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, on, t.name)
                });
                if resp.clicked() {
                    actions.push(Action::SetTheme(t.name));
                    ui.close();
                }
            }
        },
    )
    .response
    .on_hover_text("Pick a look");
}
