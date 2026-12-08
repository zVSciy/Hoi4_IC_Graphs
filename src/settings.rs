//! User settings, stored as JSON next to the game library
//! (`settings.json` in the app data folder, see [`crate::paths::data_dir`]).
//!
//! Every field has a default, so settings files from older versions load fine
//! and new options simply start with their default value.

use std::{
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// A user-defined set of countries, e.g. a multiplayer team.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupSetting {
    pub name: String,
    /// Country tags separated by spaces or commas: `"GER ITA JAP"`.
    pub tags: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // --- game & data collection
    /// Watch for `hoi4.exe` starting and stopping.
    pub watch_game: bool,
    /// Pick the DataCollection version matching the running game.
    pub auto_select_version: bool,
    /// Inject DataCollection automatically when the game starts.
    pub auto_inject: bool,
    /// Seconds to wait after the game starts before injecting (it needs to
    /// finish loading first). No wait if the game was already running.
    pub inject_delay_secs: u32,
    /// Start live monitoring after data collection is running.
    pub auto_live: bool,
    /// The folder DataCollection writes its `output_<date>_<time>.txt` files
    /// to; `None` = the game folder. Older versions stored one file here
    /// (`output_file`); [`Settings::load`] turns that into its folder.
    #[serde(alias = "output_file")]
    pub output_dir: Option<PathBuf>,

    // --- live dashboard & library
    pub live_interval_secs: u32,
    /// Store loaded files and live games in the game library.
    pub auto_save: bool,
    pub live_save_every_secs: u32,

    // --- graphs
    /// Show country names from the game's localisation instead of tags.
    pub country_names: bool,
    /// Give each country the same colour in every graph.
    pub stable_colors: bool,
    /// Default rolling average for daily values (0 = off).
    pub smoothing_days: u32,

    // --- country groups
    /// Use `custom_groups` instead of Axis / Allies.
    pub use_custom_groups: bool,
    pub custom_groups: Vec<GroupSetting>,

    // --- updates
    pub check_updates: bool,

    // --- remembered between sessions
    pub version: String,
    pub selected_countries: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            watch_game: true,
            auto_select_version: true,
            auto_inject: true,
            inject_delay_secs: 30,
            auto_live: true,
            output_dir: None,
            live_interval_secs: 2,
            auto_save: true,
            live_save_every_secs: 30,
            country_names: true,
            stable_colors: true,
            smoothing_days: 0,
            use_custom_groups: false,
            custom_groups: vec![
                GroupSetting {
                    name: "Team 1".into(),
                    tags: "GER ITA JAP".into(),
                },
                GroupSetting {
                    name: "Team 2".into(),
                    tags: "ENG SOV USA FRA".into(),
                },
            ],
            check_updates: true,
            version: String::new(),
            selected_countries: Vec::new(),
        }
    }
}

impl Settings {
    /// `settings.json` in the app's data folder ([`crate::paths::data_dir`]),
    /// or the file named by `HOI4_ANALYZER_SETTINGS`.
    pub fn default_path() -> PathBuf {
        if let Some(path) = std::env::var_os("HOI4_ANALYZER_SETTINGS").filter(|p| !p.is_empty()) {
            return PathBuf::from(path);
        }
        crate::paths::data_dir().join("settings.json")
    }

    /// Loads settings, falling back to defaults if the file is missing or broken.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Self>(&text)
                .map(Self::migrated)
                .unwrap_or_else(|err| {
                    log::warn!(
                        "Ignoring unreadable settings file {}: {err}",
                        path.display()
                    );
                    Self::default()
                }),
            Err(_) => Self::default(),
        }
    }

    /// Fixes values an older version stored differently.
    fn migrated(mut self) -> Self {
        // Once one output file, but DataCollection starts a new one every
        // session: pinning one would keep reading an old session's data.
        if let Some(path) = self.output_dir.take() {
            let is_file = path.is_file()
                || path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(crate::game::is_output_name);
            self.output_dir = if is_file {
                log::info!(
                    "Output file setting {} replaced by its folder",
                    path.display()
                );
                path.parent().map(Path::to_path_buf)
            } else {
                Some(path)
            };
        }
        self
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        // Write-then-rename so a crash never leaves a truncated file.
        let partial = path.with_extension("json.partial");
        std::fs::write(&partial, json)?;
        std::fs::rename(&partial, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_tolerates_old_files() {
        let dir = std::env::temp_dir().join(format!("hoi4_settings_{}", std::process::id()));
        let path = dir.join("settings.json");
        let settings = Settings {
            version: "1.19.5".into(),
            selected_countries: vec!["GER".into(), "SOV".into()],
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);

        // A file written by an older version lacks most fields.
        std::fs::write(&path, r#"{ "auto_save": false, "unknown_field": 1 }"#).unwrap();
        let loaded = Settings::load(&path);
        assert!(!loaded.auto_save);
        assert_eq!(
            loaded.inject_delay_secs,
            Settings::default().inject_delay_secs
        );

        // A pinned output file becomes its folder.
        std::fs::write(
            &path,
            r#"{ "output_file": "D:\\HOI4\\output_2026-12-08_03-01-17.txt" }"#,
        )
        .unwrap();
        assert_eq!(
            Settings::load(&path).output_dir,
            Some(PathBuf::from(r"D:\HOI4"))
        );

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
