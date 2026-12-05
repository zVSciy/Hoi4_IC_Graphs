//! Design tokens: a dark "war room" palette with the original tool's blue accent.
//!
//! Surfaces step up in lightness (ink → surface → raised → overlay); text is a
//! warm paper white. Faction tints echo period map colours.

use gpui::{Hsla, Rgba, rgb};

fn c(hex: u32) -> Hsla {
    Hsla::from(rgb(hex))
}

// ----- surfaces ---------------------------------------------------------------

pub fn ink() -> Hsla {
    c(0x0f1114)
}
pub fn surface() -> Hsla {
    c(0x16191d)
}
pub fn raised() -> Hsla {
    c(0x1d2126)
}
pub fn overlay() -> Hsla {
    c(0x262b31)
}
pub fn hover() -> Hsla {
    c(0x2c3239)
}
pub fn line() -> Hsla {
    c(0x2a2f36)
}
pub fn line_strong() -> Hsla {
    c(0x3a414a)
}

// ----- text -------------------------------------------------------------------

pub fn text() -> Hsla {
    c(0xe8e3d5)
}
pub fn text_muted() -> Hsla {
    c(0xa19c90)
}
pub fn text_faint() -> Hsla {
    c(0x6d6a62)
}

// ----- accents ----------------------------------------------------------------

/// Fills, bars and borders (the blue of the original egui front end, `crate::theme::ACCENT`).
pub fn accent() -> Hsla {
    let [r, g, b] = crate::theme::ACCENT;
    c(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}
pub fn accent_hover() -> Hsla {
    c(0x1c8ad8)
}
/// Text drawn on an accent fill.
pub fn on_accent() -> Hsla {
    c(0xffffff)
}
/// The accent as text or icon colour on dark surfaces; `accent()` itself is too
/// dark for small text there.
pub fn accent_text() -> Hsla {
    c(0x4aa3ec)
}
/// Second data file, kept apart from the accent.
pub fn compare() -> Hsla {
    c(0x4fb3a9)
}
pub fn warning() -> Hsla {
    c(0xd9a441)
}
pub fn danger() -> Hsla {
    c(0xe0644f)
}
pub fn success() -> Hsla {
    c(0x8db86b)
}
pub fn info() -> Hsla {
    c(0x74a7da)
}

/// Column colours of the country groups: Axis, Allies, then custom groups.
const GROUP_COLORS: [u32; 6] = [0xc45a4b, 0x5b8fc9, 0x8fae5a, 0x9b7cc6, 0x4fa7a0, 0xd9a441];

pub fn group_color(index: usize, name: &str) -> Hsla {
    if name == crate::analysis::factions::OTHER {
        c(0x8a877c)
    } else {
        c(GROUP_COLORS[index % GROUP_COLORS.len()])
    }
}

/// Series colours (shared with the HTML export).
pub fn series(index: usize) -> Hsla {
    let [r, g, b] = crate::theme::series_color(index);
    Hsla::from(Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    })
}

// ----- type -------------------------------------------------------------------

/// Condensed DIN-style face shipped with Windows: headings, labels, numbers.
pub const DISPLAY: &str = "Bahnschrift";
pub const BODY: &str = "Segoe UI";
pub const MONO: &str = "Consolas";
/// Window caption glyphs (minimise, maximise, close).
pub const CAPTION_ICONS: &str = "Segoe MDL2 Assets";
