//! Finds the functions and struct offsets DataCollection needs in any
//! `hoi4.exe`, so a game update does not need a new DLL.
//!
//! Every value is derived from the code itself. The anchors are texts the game
//! keeps in release builds (profiler labels and assertions) and arithmetic
//! that does not depend on addresses; where one place is not proof enough, all
//! places that use a field vote on its offset. If an anchor is missing or a
//! vote is not clear, [`resolve`] fails and names it: nothing is ever guessed,
//! because a wrong offset would crash the game or record wrong numbers.
//!
//! How each anchor was established is documented in
//! `docs/DATACOLLECTION_UPDATE.md`.

mod image;
mod resolve;

use std::fmt;

pub use image::{Image, image_size};
pub use resolve::resolve;

/// Equipment categories that are ships. An equipment whose category flags
/// contain one of these counts as naval production.
pub const NAVAL_CATEGORIES: u64 = 0x80_0040_03C1;

/// Dates are stored as hours since the year -5000, with 365-day years.
pub const YEAR_ZERO_HOURS: i32 = 5000 * 365 * 24;

/// What DataCollection needs to know about one build of the game. The first
/// two are addresses relative to the start of `hoi4.exe`, the rest are
/// offsets into the game's objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offsets {
    /// `CGameState::DailyUpdate(this)`, run once per game day.
    pub daily_update: u32,
    /// Global pointer to the `CGameState`.
    pub game_state: u32,
    /// `CGameState`: current date (`i32`, see [`YEAR_ZERO_HOURS`]).
    pub date: u32,
    /// `CGameState`: array of `CCountry*` by country index. Like every array
    /// here: the pointer, and the element count (`i32`) [`ARRAY_COUNT`] later.
    pub countries: u32,
    /// `CGameState`: array of country tags (`std::string`) by country index.
    pub tags: u32,
    /// `CCountry`: its `CProductionStatus*`.
    pub production: u32,
    /// `CProductionStatus`: array of equipment production lines.
    pub equipment_lines: u32,
    /// `CProductionStatus`: array of building production lines.
    pub building_lines: u32,
    /// Production line: IC per day, as fixed point with 5 decimals.
    pub speed: u32,
    /// Size of that number in bytes, 4 or 8.
    pub speed_size: u32,
    /// Equipment production line: the equipment it makes.
    pub equipment: u32,
    /// Equipment: category flags (`u64`, see [`NAVAL_CATEGORIES`]).
    pub categories: u32,
}

/// Where an array keeps its element count, relative to its pointer.
pub const ARRAY_COUNT: u32 = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    NotAnExe,
    /// This part of the game's code was not found or is ambiguous.
    NotFound {
        what: &'static str,
        detail: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnExe => write!(f, "not a 64-bit Windows program"),
            Self::NotFound { what, detail } => write!(f, "could not find {what} ({detail})"),
        }
    }
}

impl std::error::Error for Error {}

/// [`resolve`] for an `.exe` file on disk.
pub fn resolve_file(path: &std::path::Path) -> Result<Offsets, String> {
    let file = std::fs::read(path).map_err(|e| format!("could not read the game: {e}"))?;
    Image::from_file(&file)
        .and_then(|image| resolve(&image))
        .map_err(|e| e.to_string())
}
