//! Home Base's dark looks, taken from the user's other apps. The first two: Emerald (Disk Scan's
//! app.css) and Royal (the Website's "royal" tone in glass.css). The see-through glass
//! colors there are written here as the solid color they end up as.

use eframe::egui::Color32;
use std::sync::atomic::{AtomicU8, Ordering};

const fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub struct Palette {
    pub name: &'static str,
    /// Window background, top left to bottom right.
    pub bg: Color32,
    pub bg_glow: Color32,
    pub card: Color32,
    pub edge: Color32,
    pub hero: Color32,
    pub hero_edge: Color32,
    pub row: Color32,
    pub row_selected: Color32,
    pub input: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Accent for text and outlines.
    pub accent: Color32,
    /// Main buttons: fill and the text on it.
    pub accent_fill: Color32,
    pub accent_ink: Color32,
    pub select: Color32,
    pub info_bg: Color32,
    pub warn_bg: Color32,
    pub warn_edge: Color32,
    pub warn_text: Color32,
    pub good: Color32,
    pub active: Color32,
    pub waiting: Color32,
    pub paused: Color32,
    pub idea: Color32,
    pub done: Color32,
}

static EMERALD: Palette = Palette {
    name: "Emerald",
    bg: c(0x04130d),
    bg_glow: c(0x0a2a1e),
    card: c(0x0e2c21),
    edge: c(0x2a4e3f),
    hero: c(0x133a2b),
    hero_edge: c(0x2a7a50),
    row: c(0x0a2219),
    row_selected: c(0x164832),
    input: c(0x071c14),
    button: c(0x1a3c2f),
    button_hover: c(0x24503f),
    text: c(0xecf8f1),
    muted: c(0xb4cfc1),
    accent: c(0x50d88a),
    accent_fill: c(0x2ecc71),
    accent_ink: c(0x03140c),
    select: c(0x1d6b43),
    info_bg: c(0x12402c),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x50d88a),
    active: c(0x2ecc71),
    waiting: c(0xffb347),
    paused: c(0xc3c9c6),
    idea: c(0xc4a6ff),
    done: c(0x8fb0a0),
};

static ROYAL: Palette = Palette {
    name: "Royal",
    bg: c(0x0b0814),
    bg_glow: c(0x261740),
    card: c(0x1d1431),
    edge: c(0x51406b),
    hero: c(0x2b1c4a),
    hero_edge: c(0x9063d9),
    row: c(0x120e21),
    row_selected: c(0x48287d),
    input: c(0x171128),
    button: c(0x2f2147),
    button_hover: c(0x443071),
    text: c(0xf6f3ff),
    muted: c(0xc0b9d6),
    accent: c(0xc4a6ff),
    accent_fill: c(0x7536cb),
    accent_ink: c(0xffffff),
    select: c(0x5b36a0),
    info_bg: c(0x352058),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xb3b0c4),
    idea: c(0x76e4ff),
    done: c(0x9a90b5),
};

static AURORA: Palette = Palette {
    name: "Aurora",
    bg: c(0x050409),
    bg_glow: c(0x252033),
    card: c(0x1b1629),
    edge: c(0x3a1e6d),
    hero: c(0x2d1b51),
    hero_edge: c(0x7b52c4),
    row: c(0x100d19),
    row_selected: c(0x462186),
    input: c(0x0d0a14),
    button: c(0x2f1b54),
    button_hover: c(0x5425a5),
    text: c(0xf5f2ff),
    muted: c(0xc3bbd7),
    accent: c(0xc4a6ff),
    accent_fill: c(0x6a32c4),
    accent_ink: c(0xffffff),
    select: c(0x5425a5),
    info_bg: c(0x3d1f73),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xf597cc),
    done: c(0x9fa8a8),
};

static EMBER: Palette = Palette {
    name: "Ember",
    bg: c(0x0f0d0d),
    bg_glow: c(0x351717),
    card: c(0x2a2223),
    edge: c(0x4b2927),
    hero: c(0x3d2626),
    hero_edge: c(0x9c3937),
    row: c(0x1c1818),
    row_selected: c(0x432726),
    input: c(0x181415),
    button: c(0x3f2626),
    button_hover: c(0x662e2b),
    text: c(0xf5f0e6),
    muted: c(0xb8ada3),
    accent: c(0xff6262),
    accent_fill: c(0xff4d4d),
    accent_ink: c(0x0a0909),
    select: c(0x662e2b),
    info_bg: c(0x4e2928),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

static OCEAN: Palette = Palette {
    name: "Ocean",
    bg: c(0x0d0e13),
    bg_glow: c(0x192539),
    card: c(0x1f2433),
    edge: c(0x2a3b5d),
    hero: c(0x25314c),
    hero_edge: c(0x4168ac),
    row: c(0x161923),
    row_selected: c(0x26324d),
    input: c(0x13161e),
    button: c(0x26324e),
    button_hover: c(0x334d80),
    text: c(0xedf2fc),
    muted: c(0xadb5c7),
    accent: c(0x5b9bff),
    accent_fill: c(0x5b9bff),
    accent_ink: c(0x090a0d),
    select: c(0x334d80),
    info_bg: c(0x2b3d61),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

static TOXIC: Palette = Palette {
    name: "Toxic",
    bg: c(0x0b0f0d),
    bg_glow: c(0x1d301c),
    card: c(0x1c2620),
    edge: c(0x2a4631),
    hero: c(0x24392a),
    hero_edge: c(0x4e8d4e),
    row: c(0x141a16),
    row_selected: c(0x305237),
    input: c(0x111714),
    button: c(0x253b2b),
    button_hover: c(0x36613f),
    text: c(0xe6f7e6),
    muted: c(0xa8c2ad),
    accent: c(0x7ae06a),
    accent_fill: c(0x7ae06a),
    accent_ink: c(0x080a09),
    select: c(0x36613f),
    info_bg: c(0x2c4933),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

static GOLD: Palette = Palette {
    name: "Gold",
    bg: c(0x0f0e0a),
    bg_glow: c(0x352e11),
    card: c(0x29251a),
    edge: c(0x4b421d),
    hero: c(0x3d361c),
    hero_edge: c(0x9c8526),
    row: c(0x1c1a12),
    row_selected: c(0x564b1e),
    input: c(0x181610),
    button: c(0x3e371c),
    button_hover: c(0x66591f),
    text: c(0xfaf2d6),
    muted: c(0xc7bd99),
    accent: c(0xffd633),
    accent_fill: c(0xffd633),
    accent_ink: c(0x0a0a07),
    select: c(0x66591f),
    info_bg: c(0x4e441d),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

static VOID: Palette = Palette {
    name: "Void",
    bg: c(0x0f0b14),
    bg_glow: c(0x291d3a),
    card: c(0x241c30),
    edge: c(0x432b62),
    hero: c(0x36254d),
    hero_edge: c(0x7a50b3),
    row: c(0x1a1422),
    row_selected: c(0x392652),
    input: c(0x16111e),
    button: c(0x382650),
    button_hover: c(0x5c388a),
    text: c(0xf2ebfc),
    muted: c(0xbdadd1),
    accent: c(0xb37dff),
    accent_fill: c(0xb37dff),
    accent_ink: c(0x0a080e),
    select: c(0x5c388a),
    info_bg: c(0x462d66),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

static FOREST: Palette = Palette {
    name: "Forest",
    bg: c(0x0b110b),
    bg_glow: c(0x202f18),
    card: c(0x1c281b),
    edge: c(0x2e4d2b),
    hero: c(0x273d24),
    hero_edge: c(0x5a8d44),
    row: c(0x141c13),
    row_selected: c(0x30512d),
    input: c(0x111911),
    button: c(0x283f25),
    button_hover: c(0x3d6b38),
    text: c(0xedfae0),
    muted: c(0xb3c7a3),
    accent: c(0x8fcb5a),
    accent_fill: c(0x8fcb5a),
    accent_ink: c(0x080c08),
    select: c(0x3d6b38),
    info_bg: c(0x30502c),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

static FROST: Palette = Palette {
    name: "Frost",
    bg: c(0x0b0f14),
    bg_glow: c(0x1a2d3a),
    card: c(0x1a2430),
    edge: c(0x284763),
    hero: c(0x22384d),
    hero_edge: c(0x4586b4),
    row: c(0x121a22),
    row_selected: c(0x2b4e6e),
    input: c(0x10161e),
    button: c(0x233a50),
    button_hover: c(0x33638c),
    text: c(0xedf7ff),
    muted: c(0xadc2d1),
    accent: c(0x66c8ff),
    accent_fill: c(0x66c8ff),
    accent_ink: c(0x080a0e),
    select: c(0x33638c),
    info_bg: c(0x294a67),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

static GRAPHITE: Palette = Palette {
    name: "Graphite",
    bg: c(0x121214),
    bg_glow: c(0x222225),
    card: c(0x25262b),
    edge: c(0x40444e),
    hero: c(0x35373f),
    hero_edge: c(0x7f828f),
    row: c(0x1c1c20),
    row_selected: c(0x434651),
    input: c(0x19191c),
    button: c(0x363941),
    button_hover: c(0x575c6b),
    text: c(0xf2f4fa),
    muted: c(0xb3b5c2),
    accent: c(0xc8c8d2),
    accent_fill: c(0xc8c8d2),
    accent_ink: c(0x0d0d0e),
    select: c(0x575c6b),
    info_bg: c(0x434651),
    warn_bg: c(0x3a2b12),
    warn_edge: c(0xb07a2e),
    warn_text: c(0xffd9a3),
    good: c(0x5fe0a0),
    active: c(0x4ade80),
    waiting: c(0xffb347),
    paused: c(0xc0c3c8),
    idea: c(0xc4a6ff),
    done: c(0x9fa8a8),
};

pub static ALL: [&Palette; 11] = [
    &EMERALD, &ROYAL, &AURORA, &EMBER, &OCEAN, &TOXIC, &GOLD, &VOID, &FOREST, &FROST, &GRAPHITE,
];
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The look in use.
pub fn pal() -> &'static Palette {
    let i = CURRENT.load(Ordering::Relaxed) as usize;
    ALL.get(i).copied().unwrap_or(&EMERALD)
}

/// Use the look with this name. An unknown name gives Emerald.
pub fn set(name: &str) {
    let i = ALL.iter().position(|p| p.name.eq_ignore_ascii_case(name));
    CURRENT.store(i.unwrap_or(0) as u8, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }

    /// Every text color is easy to read (WCAG 4.5 to 1) on every surface it sits on.
    #[test]
    fn text_is_readable_in_every_look() {
        for p in ALL {
            let mut pairs = vec![
                (p.accent_ink, p.accent_fill),
                (p.warn_text, p.warn_bg),
                (p.text, p.info_bg),
                (p.text, p.button_hover),
                (p.text, p.select),
            ];
            for bg in [
                p.bg,
                p.bg_glow,
                p.card,
                p.hero,
                p.row,
                p.row_selected,
                p.input,
                p.button,
            ] {
                pairs.extend([(p.text, bg), (p.muted, bg)]);
            }
            for bg in [p.card, p.hero, p.row, p.row_selected] {
                pairs.extend([(p.accent, bg), (p.warn_text, bg)]);
            }
            for state in [p.active, p.waiting, p.paused, p.idea, p.done, p.good] {
                pairs.push((state, p.card));
            }
            for (a, b) in pairs {
                let (x, y) = (light(a), light(b));
                let ratio = (x.max(y) + 0.05) / (x.min(y) + 0.05);
                assert!(ratio >= 4.5, "{}: {a:?} on {b:?} is {ratio:.1}", p.name);
            }
        }
    }
}
