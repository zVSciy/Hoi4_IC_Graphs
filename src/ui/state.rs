//! The application model: data files, country selection, game automation,
//! library, live monitoring and settings.
//!
//! Views hold an `Entity<AppState>`, read it while rendering and call its
//! methods from event handlers. Work that blocks (parsing, injecting, saving,
//! network, file dialogs) runs on gpui's background executor; results come
//! back on the main thread through [`AppState::run_bg`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use gpui::{AppContext, Context, EventEmitter, SharedString};
use rustc_hash::{FxHashMap, FxHashSet};

use super::dialogs;
use crate::{
    analysis::{
        self, Align, GraphData, Group, Source,
        factions::{self, CountryLists, Grouping, Labels},
        rankings,
    },
    data::{self, Dataset, Metric, Tag},
    game::{self, CountryNames, GameEvent, GameWatcher, OutputSnapshot, RunningGame},
    inject::{self, DllKind},
    library::{self, GameMeta, Library, SaveOutcome},
    live::{LibrarySink, LiveEvent, LiveMonitor, LiveTarget},
    logging,
    settings::Settings,
    update::{self, Update},
};

/// Countries graphed live when nothing is selected.
const LIVE_DEFAULT_COUNTRIES: usize = 10;
/// How often background sources (game watcher, live monitor, log) are polled.
const TICK: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Theatre,
    Charts,
    Live,
    Library,
    Rankings,
    Settings,
}

impl Page {
    pub const ALL: [Self; 6] = [
        Self::Theatre,
        Self::Charts,
        Self::Live,
        Self::Library,
        Self::Rankings,
        Self::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Theatre => "Theatre",
            Self::Charts => "Charts",
            Self::Live => "Live",
            Self::Library => "Library",
            Self::Rankings => "Rankings",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub enum AppEvent {
    /// A graph was built; the charts page opens it in a new tab.
    OpenGraph(Arc<GraphData>),
    Toast(ToastKind, SharedString),
    Navigate(Page),
}

/// Size and modification time, to detect a file that changed since it was parsed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

#[derive(Default)]
pub enum LoadState {
    #[default]
    Empty,
    Loading,
    Ready {
        data: Arc<Dataset>,
        stamp: Option<FileStamp>,
    },
    Failed(String),
}

/// Where a data slot's content comes from.
pub enum SlotSource {
    File(PathBuf),
    Library { id: i64, name: String },
}

#[derive(Default)]
pub struct FileSlot {
    pub source: Option<SlotSource>,
    pub state: LoadState,
    /// File state last stored in the library, to skip redundant saves.
    saved: Option<FileStamp>,
    /// A library save of this slot is running.
    pub saving: bool,
}

impl FileSlot {
    pub fn path(&self) -> Option<&Path> {
        match &self.source {
            Some(SlotSource::File(path)) => Some(path),
            _ => None,
        }
    }

    /// Short name: the file name, or the library game.
    pub fn title(&self) -> Option<String> {
        match &self.source {
            None => None,
            Some(SlotSource::File(path)) => Some(file_name(path)),
            Some(SlotSource::Library { id, name }) => Some(format!("{name}  (library #{id})")),
        }
    }

    pub fn data(&self) -> Option<&Arc<Dataset>> {
        match &self.state {
            LoadState::Ready { data, .. } => Some(data),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphRequest {
    Individual,
    Factions,
    CompareIndividual,
    CompareFactions,
}

impl GraphRequest {
    fn needs_both_files(self) -> bool {
        matches!(self, Self::CompareIndividual | Self::CompareFactions)
    }

    fn by_group(self) -> bool {
        matches!(self, Self::Factions | Self::CompareFactions)
    }

    fn title_suffix(self) -> &'static str {
        match self {
            Self::Individual => " (File 1)",
            Self::Factions => " - Combined Groups (File 1)",
            Self::CompareIndividual => " - Country Comparison",
            Self::CompareFactions => " - Group Comparison",
        }
    }
}

/// The automatic game mode's progress for the running game.
#[derive(Default)]
pub struct Automation {
    pub game: Option<RunningGame>,
    /// DataCollection version made for the running game.
    pub dll: Option<String>,
    /// When to inject automatically.
    pub inject_at: Option<Instant>,
    /// Live monitoring was started for this game.
    live_started: bool,
}

/// Live monitoring of the file the game writes.
pub struct Live {
    monitor: Option<LiveMonitor>,
    pub interval_secs: u32,
    pub data: Option<Arc<Dataset>>,
    /// Bumped whenever new live data arrives.
    pub data_gen: u64,
    pub status: SharedString,
    pub updated_at: Option<String>,
    /// The file the monitor is reading.
    pub following: Option<PathBuf>,
}

impl Live {
    pub fn is_monitoring(&self) -> bool {
        self.monitor.is_some()
    }
}

pub struct AppState {
    pub files: [FileSlot; 2],
    pub grouping: Grouping,
    pub countries: CountryLists,
    pub names: CountryNames,
    pub selected: FxHashSet<Tag>,
    /// Bumped whenever the selection or labels change.
    pub selection_gen: u64,
    persisted_gen: u64,
    pub versions: Vec<String>,
    pub version: usize,
    pub admin_menu: bool,
    pub injecting: bool,
    pub status: SharedString,
    /// Bumped with every new status message (replays its entrance).
    pub status_serial: u64,
    pub library: Option<Library>,
    pub library_error: Option<String>,
    pub library_games: Vec<GameMeta>,
    pub library_versions: Vec<String>,
    /// Decoded library games, by id.
    library_data: FxHashMap<i64, Arc<Dataset>>,
    /// Games ticked in the library; their countries are selectable.
    pub library_selection: Vec<i64>,
    pub settings: Settings,
    settings_path: PathBuf,
    /// What is on disk, to save only real changes.
    saved_settings: Settings,
    watcher: Option<GameWatcher>,
    pub automation: Automation,
    pub live: Live,
    pub update: Option<Update>,
    pub update_status: SharedString,
    log_len: usize,
    /// Bumped when new log lines arrive.
    pub log_gen: u64,
}

impl EventEmitter<AppEvent> for AppState {}

impl AppState {
    /// `initial_files` (e.g. from the command line) are loaded into File 1 / 2.
    pub fn new(initial_files: Vec<PathBuf>, cx: &mut Context<Self>) -> Self {
        let settings_path = Settings::default_path();
        let settings = Settings::load(&settings_path);
        let versions = inject::available_versions();
        let version = versions
            .iter()
            .position(|v| *v == settings.version)
            .unwrap_or(0);
        let (library, library_error) = match Library::open(&Library::default_path()) {
            Ok(library) => {
                log::info!("Game library: {}", library.path().display());
                (Some(library), None)
            }
            Err(err) => {
                log::error!("Game library unavailable: {err}");
                (None, Some(err.to_string()))
            }
        };
        let names = game::install_dir()
            .map(|dir| CountryNames::load(&dir))
            .unwrap_or_else(CountryNames::builtin);
        let selected = settings
            .selected_countries
            .iter()
            .filter_map(|t| Tag::from_bytes(t.as_bytes()))
            .collect();
        let mut state = Self {
            files: Default::default(),
            grouping: grouping_from(&settings),
            countries: CountryLists::default(),
            names,
            selected,
            selection_gen: 0,
            persisted_gen: 0,
            versions,
            version,
            admin_menu: inject::admin_menu_available(),
            injecting: false,
            status: SharedString::default(),
            status_serial: 0,
            library,
            library_error,
            library_games: Vec::new(),
            library_versions: Vec::new(),
            library_data: FxHashMap::default(),
            library_selection: Vec::new(),
            live: Live {
                monitor: None,
                interval_secs: settings.live_interval_secs.max(1),
                data: None,
                data_gen: 0,
                status: "Ready".into(),
                updated_at: None,
                following: None,
            },
            saved_settings: settings.clone(),
            settings,
            settings_path,
            watcher: None,
            automation: Automation::default(),
            update: None,
            update_status: SharedString::default(),
            log_len: 0,
            log_gen: 0,
        };
        state.set_status("Ready. Load a data file, or drop one onto the window.");
        state.refresh_library();
        if state.settings.watch_game {
            state.watcher = Some(GameWatcher::start(|| {}));
        }
        if state.settings.check_updates && update::current_release().is_some() {
            state.check_for_updates(cx);
        }
        for (slot, path) in initial_files.into_iter().take(2).enumerate() {
            state.load(slot, path, cx);
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        state
    }

    // ----- small helpers -------------------------------------------------------

    pub fn set_status(&mut self, message: impl Into<SharedString>) {
        self.status = message.into();
        self.status_serial += 1;
        log::info!("Status: {}", self.status);
    }

    fn toast(&mut self, kind: ToastKind, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        let message = message.into();
        match kind {
            ToastKind::Error => log::error!("{message}"),
            _ => log::info!("{message}"),
        }
        cx.emit(AppEvent::Toast(kind, message));
    }

    /// Reports a failure: toast plus status line.
    fn fail(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        let message = message.into();
        self.set_status(message.clone());
        self.toast(ToastKind::Error, message, cx);
        cx.notify();
    }

    pub fn labels(&self) -> Labels<'_> {
        Labels {
            names: self.settings.country_names.then_some(&self.names),
            stable_colors: self.settings.stable_colors,
        }
    }

    /// Display name of a tag (country name when enabled).
    pub fn country_name(&self, tag: Tag) -> Option<&str> {
        self.settings
            .country_names
            .then(|| self.names.get(tag))
            .flatten()
    }

    pub fn current_version(&self) -> Option<String> {
        self.versions.get(self.version).cloned()
    }

    /// The HOI4 version to store with a game: the selected one, or with the
    /// automatic DLL the one that is running or installed.
    fn recorded_version(&self) -> String {
        match self.current_version() {
            Some(version) if version != inject::AUTO => version,
            _ => self
                .automation
                .game
                .as_ref()
                .and_then(|g| g.version.clone())
                .or_else(|| game::version(&self.game_dir()?))
                .map(|v| inject::short_version(&v))
                .unwrap_or_default(),
        }
    }

    fn library_sink(&self) -> Option<LibrarySink> {
        let library = self.library.as_ref().filter(|_| self.settings.auto_save)?;
        Some(LibrarySink {
            database: library.path().to_path_buf(),
            version: self.recorded_version(),
            every: Duration::from_secs(u64::from(self.settings.live_save_every_secs.max(5))),
        })
    }

    /// The folder of the running game, else of the installed one.
    fn game_dir(&self) -> Option<PathBuf> {
        self.automation
            .game
            .as_ref()
            .map(|g| g.dir.clone())
            .or_else(game::install_dir)
    }

    /// The folder DataCollection writes to: the configured one, else the
    /// game folder.
    fn output_dir(&self) -> Option<PathBuf> {
        self.settings.output_dir.clone().or_else(|| self.game_dir())
    }

    /// [`Self::output_dir`] for a background thread: looking for the game
    /// installation can take a moment.
    fn output_dir_lazy(&self) -> impl FnOnce() -> Option<PathBuf> + Send + 'static {
        let known = self
            .settings
            .output_dir
            .clone()
            .or_else(|| self.automation.game.as_ref().map(|g| g.dir.clone()));
        move || known.or_else(game::install_dir)
    }

    /// The newest `output_<date>_<time>.txt` DataCollection wrote.
    pub fn output_path(&self) -> Option<PathBuf> {
        game::newest_output(&self.output_dir()?, None)
    }

    /// Follows the output file DataCollection writes in `dir` from now on,
    /// skipping the files of earlier sessions already there.
    fn new_output_target(dir: PathBuf) -> LiveTarget {
        let existing = OutputSnapshot::take(&dir);
        LiveTarget::NewestOutput {
            dir,
            existing: Some(existing),
        }
    }

    /// Runs `work` on a background thread and hands its result to `done` on
    /// the main thread.
    fn run_bg<R: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        let task = cx.background_spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                done(this, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    // ----- periodic work -------------------------------------------------------

    fn tick(&mut self, cx: &mut Context<Self>) {
        let mut changed = self.pump_game_events(cx);
        changed |= self.pump_live(cx);
        // The countdown to automatic injection is on screen.
        changed |= self.automation.inject_at.is_some();
        let log_len = logging::lines().map_or(0, |l| l.len());
        if log_len != self.log_len {
            self.log_len = log_len;
            self.log_gen += 1;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        self.update_status = "Checking…".into();
        self.run_bg(cx, update::check, |this, result, cx| {
            this.update_status = match &result {
                Ok(Some(update)) => format!("{} is available.", update.tag),
                Ok(None) => "You have the latest release.".to_owned(),
                Err(err) => format!("Update check failed: {err}"),
            }
            .into();
            if let Ok(Some(update)) = result {
                this.set_status(format!("A new release is available: {}", update.tag));
                this.toast(
                    ToastKind::Info,
                    format!("Release {} is available.", update.tag),
                    cx,
                );
                this.update = Some(update);
            }
        });
    }

    // ----- data files ----------------------------------------------------------

    pub fn browse_file(&mut self, slot: usize, cx: &mut Context<Self>) {
        let title = format!("Select Data File {}", slot + 1);
        self.run_bg(
            cx,
            move || dialogs::open_data_file(&title),
            move |this, path, cx| match path {
                Some(path) => this.load(slot, path, cx),
                None => this.set_status("File selection cancelled."),
            },
        );
    }

    /// Loads the newest output file DataCollection wrote into Data File 1.
    pub fn load_latest_output(&mut self, cx: &mut Context<Self>) {
        let dir = self.output_dir_lazy();
        self.run_bg(
            cx,
            move || game::newest_output(&dir()?, None),
            |this, path, cx| match path {
                Some(path) if path.is_file() => this.load(0, path, cx),
                _ => this.fail(
                    "No DataCollection output file was found in the HOI4 folder.",
                    cx,
                ),
            },
        );
    }

    /// Starts parsing `path` into `slot` on a worker thread.
    pub fn load(&mut self, slot: usize, path: PathBuf, cx: &mut Context<Self>) {
        self.set_status(format!("Loading File {}: {}…", slot + 1, file_name(&path)));
        self.files[slot] = FileSlot {
            source: Some(SlotSource::File(path.clone())),
            state: LoadState::Loading,
            saved: None,
            saving: false,
        };
        cx.notify();
        let target = path.clone();
        self.run_bg(
            cx,
            move || {
                let stamp = FileStamp::of(&path);
                let result = data::load_file(&path)
                    .map(Arc::new)
                    .map_err(|e| e.to_string());
                (stamp, result)
            },
            move |this, (stamp, result), cx| {
                // Ignore results for a file that has since been replaced.
                if this.files[slot].path() != Some(target.as_path()) {
                    return;
                }
                let name = file_name(&target);
                match result {
                    Ok(data) => {
                        this.set_status(format!(
                            "Loaded File {}: {name} ({} dates, {} countries)",
                            slot + 1,
                            data.dates().len(),
                            data.tags().len()
                        ));
                        this.files[slot].state = LoadState::Ready { data, stamp };
                        this.refresh_country_lists();
                        if this.settings.auto_save {
                            this.save_slot(slot, cx);
                        }
                    }
                    Err(err) => {
                        this.files[slot].state = LoadState::Failed(err.clone());
                        this.fail(format!("Could not load File {}: {err}", slot + 1), cx);
                    }
                }
            },
        );
    }

    pub fn clear_slot(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.files[slot] = FileSlot::default();
        self.refresh_country_lists();
        self.set_status(format!("Data File {} cleared.", slot + 1));
        cx.notify();
    }

    /// Files dropped onto the window: two fill both slots, one goes to the
    /// first empty slot (or replaces File 1).
    pub fn handle_dropped(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let paths: Vec<&PathBuf> = paths.iter().filter(|p| p.is_file()).collect();
        match paths.as_slice() {
            [] => {}
            [one] => {
                let slot = self
                    .files
                    .iter()
                    .position(|f| f.source.is_none())
                    .unwrap_or(0);
                self.load(slot, (*one).clone(), cx);
            }
            [first, second, ..] => {
                self.load(0, (*first).clone(), cx);
                self.load(1, (*second).clone(), cx);
            }
        }
    }

    // ----- HOI4 integration ----------------------------------------------------

    pub fn set_version(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.versions.len() && index != self.version {
            self.version = index;
            self.persist_changes();
            cx.notify();
        }
    }

    pub fn inject(&mut self, kind: DllKind, version: Option<String>, cx: &mut Context<Self>) {
        let Some(version) = version.or_else(|| self.current_version()) else {
            return self.fail(
                "No DataCollection version is available. Add the DLL for your HOI4 version in Settings.",
                cx,
            );
        };
        self.injecting = true;
        self.set_status(match kind {
            DllKind::DataCollection => format!(
                "Starting data collection ({})…",
                inject::version_label(&version)
            ),
            DllKind::AdminMenu => "Attaching the admin menu…".to_owned(),
        });
        cx.notify();
        // The DLL starts a new output file when it loads; the files already
        // there belong to earlier sessions, so note them first. (A DLL that
        // was already loaded keeps writing its file, which then counts as new
        // as soon as it grows.)
        let output_dir = self.output_dir_lazy();
        self.run_bg(
            cx,
            move || {
                let existing = (kind == DllKind::DataCollection)
                    .then(output_dir)
                    .flatten()
                    .map(|dir| {
                        let existing = OutputSnapshot::take(&dir);
                        LiveTarget::NewestOutput {
                            dir,
                            existing: Some(existing),
                        }
                    });
                let result = inject::inject(kind, &version).map_err(|e| e.to_string());
                (existing, result)
            },
            move |this, (target, result), cx| {
                this.injecting = false;
                match result {
                    Ok(message) => {
                        this.set_status(message);
                        this.toast(ToastKind::Success, message, cx);
                        if this.settings.auto_live
                            && let Some(target) = target
                        {
                            this.start_auto_live(target, cx);
                        }
                    }
                    Err(err) => this.fail(err, cx),
                }
            },
        );
    }

    fn pump_game_events(&mut self, cx: &mut Context<Self>) -> bool {
        let events: Vec<GameEvent> = match &self.watcher {
            Some(watcher) => watcher.events().collect(),
            None => return false,
        };
        let changed = !events.is_empty();
        for event in events {
            match event {
                GameEvent::Started(game) => self.on_game_started(game, cx),
                GameEvent::Exited => self.on_game_exited(cx),
            }
        }
        if let Some(at) = self.automation.inject_at
            && Instant::now() >= at
        {
            self.automation.inject_at = None;
            let dll = self.automation.dll.clone();
            if dll.is_some() && !self.injecting {
                self.inject(DllKind::DataCollection, dll, cx);
            }
        }
        changed
    }

    fn on_game_started(&mut self, game: RunningGame, cx: &mut Context<Self>) {
        let version = game
            .version
            .clone()
            .unwrap_or_else(|| "(unknown version)".into());
        let reported = game.version.as_deref().unwrap_or_default();
        let dll = inject::match_game_version(reported, &self.versions).map(str::to_owned);
        if !self.names.has_game_names() {
            self.names = CountryNames::load(&game.dir);
            self.selection_gen += 1;
        }
        match &dll {
            Some(dll) => {
                if self.settings.auto_select_version
                    && let Some(i) = self.versions.iter().position(|v| v == dll)
                {
                    self.version = i;
                }
                let next = if self.settings.auto_inject {
                    let delay = if game.was_running {
                        0
                    } else {
                        self.settings.inject_delay_secs
                    };
                    self.automation.inject_at =
                        Some(Instant::now() + Duration::from_secs(u64::from(delay)));
                    if delay > 0 {
                        format!(" Data collection starts in {delay} s.")
                    } else {
                        " Starting data collection.".to_owned()
                    }
                } else {
                    String::new()
                };
                self.set_status(format!(
                    "HOI4 {version} detected (DataCollection: {}).{next}",
                    inject::version_label(dll)
                ));
                self.toast(ToastKind::Info, format!("HOI4 {version} detected."), cx);
            }
            None => {
                let message = format!(
                    "HOI4 {version} detected, but there is no DataCollection DLL for it. \
                     Add one in Settings."
                );
                self.set_status(message.clone());
                self.toast(ToastKind::Error, message, cx);
            }
        }
        self.automation.game = Some(game);
        self.automation.dll = dll;
        self.automation.live_started = false;
    }

    fn on_game_exited(&mut self, cx: &mut Context<Self>) {
        if self.automation.live_started {
            // Stopping stores the last data in the library.
            self.stop_live(cx);
        }
        self.automation = Automation::default();
        self.set_status("HOI4 closed.");
    }

    /// Starts live monitoring of the output file the injected DLL writes; the
    /// file is found (and loaded as Data File 1) once it exists.
    fn start_auto_live(&mut self, target: LiveTarget, cx: &mut Context<Self>) {
        if !self.live.is_monitoring() {
            self.start_live_on(target, cx);
        }
        self.automation.live_started = true;
        cx.emit(AppEvent::Navigate(Page::Live));
    }

    // ----- live monitoring -----------------------------------------------------

    /// The file live monitoring reads (or would read): the one being
    /// monitored, else Data File 1, else the game's newest output file.
    pub fn live_file(&self) -> Option<PathBuf> {
        if self.live.is_monitoring() {
            return self.live.following.clone();
        }
        self.files[0]
            .path()
            .map(Path::to_path_buf)
            .or_else(|| self.output_path())
    }

    /// What "Start monitoring" follows: Data File 1, else the game's output.
    /// A DataCollection output file in Data File 1 most likely holds an
    /// earlier session, so its folder is followed instead: the file itself
    /// only if it is still being written, else the next session's file.
    fn live_target(&self) -> Option<LiveTarget> {
        match self.files[0].path() {
            Some(path) if !is_output_file(path) => Some(LiveTarget::File(path.to_path_buf())),
            Some(path) => Some(Self::new_output_target(path.parent()?.to_path_buf())),
            None => Some(Self::new_output_target(self.output_dir()?)),
        }
    }

    pub fn start_live(&mut self, cx: &mut Context<Self>) {
        match self.live_target() {
            Some(target) => self.start_live_on(target, cx),
            None => self.fail(
                "HOI4 was not found. Load Data File 1 first to monitor it live.",
                cx,
            ),
        }
    }

    fn start_live_on(&mut self, target: LiveTarget, cx: &mut Context<Self>) {
        log::info!("Live monitoring {target:?}");
        self.live.following = None;
        self.live.monitor = Some(LiveMonitor::start(
            target,
            Duration::from_secs(u64::from(self.live.interval_secs.max(1))),
            self.library_sink(),
            || {},
        ));
        self.live.status = "Monitoring started".into();
        cx.notify();
    }

    /// The monitor found the file to read. A detected game output file is
    /// also loaded as Data File 1, unless that holds something else.
    fn on_live_following(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        log::info!("Live: reading {}", path.display());
        let previous = self.live.following.replace(path.clone());
        let slot = self.files[0].path();
        // Empty, still showing the file followed before this one, or showing
        // an earlier session's output from the same folder.
        let earlier_output =
            slot.is_some_and(|slot| is_output_file(slot) && slot.parent() == path.parent());
        let replace = slot != Some(path.as_path())
            && (slot.is_none() || slot == previous.as_deref() || earlier_output);
        if replace {
            self.set_status(format!(
                "Found the game's output file: {}",
                file_name(&path)
            ));
            self.load(0, path, cx);
        }
    }

    pub fn stop_live(&mut self, cx: &mut Context<Self>) {
        // Dropping the monitor stops it; it stores the last data first.
        self.live.following = None;
        if self.live.monitor.take().is_some() {
            self.live.status = "Monitoring stopped".into();
            log::info!("Live monitoring stopped");
            cx.notify();
        }
    }

    pub fn live_refresh_now(&mut self) {
        if let Some(monitor) = &self.live.monitor {
            monitor.poll_now();
        }
    }

    pub fn set_live_interval(&mut self, secs: u32, cx: &mut Context<Self>) {
        self.live.interval_secs = secs.clamp(1, 3600);
        cx.notify();
    }

    fn pump_live(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(monitor) = &self.live.monitor else {
            return false;
        };
        let mut latest = None;
        let mut status = None;
        let mut saved = Vec::new();
        let mut following = Vec::new();
        for event in monitor.events() {
            match event {
                LiveEvent::Following(path) => following.push(path),
                LiveEvent::Updated(data) => latest = Some(data),
                LiveEvent::Status(message) => status = Some(message),
                LiveEvent::Saved(Ok(outcome)) => {
                    if !matches!(outcome, SaveOutcome::Unchanged(_)) {
                        status = Some(format!(
                            "Saved to the game library (game #{})",
                            outcome.id()
                        ));
                    }
                    saved.push(outcome);
                }
                LiveEvent::Saved(Err(err)) => {
                    status = Some(format!("Could not save to the game library: {err}"));
                }
            }
        }
        let changed =
            latest.is_some() || status.is_some() || !saved.is_empty() || !following.is_empty();
        for path in following {
            self.on_live_following(path, cx);
        }
        if let Some(message) = status {
            log::info!("Live: {message}");
            self.live.status = message.into();
        }
        if let Some(data) = latest {
            self.live.data = Some(data);
            self.live.data_gen += 1;
            self.live.updated_at = Some(logging::clock());
        }
        for outcome in saved {
            self.on_library_changed(outcome);
        }
        changed
    }

    /// The live graph: the selected countries, or the biggest producers.
    pub fn live_graph(&self) -> Option<GraphData> {
        let data = self.live.data.as_ref()?;
        let selected = self.selected_tags();
        let tags: Vec<Tag> = if selected.is_empty() {
            rankings::rank(data, &[Metric::Mil], usize::MAX, 1)
                .iter()
                .take(LIVE_DEFAULT_COUNTRIES)
                .map(|r| data.tags()[r.row])
                .collect()
        } else {
            selected
        };
        let groups = factions::individual_groups(&tags, self.labels());
        analysis::build(
            &[Source {
                dataset: data,
                suffix: "",
            }],
            &groups,
            " - Live",
        )
    }

    // ----- countries -----------------------------------------------------------

    /// Countries come from both data files and the games ticked in the library.
    fn refresh_country_lists(&mut self) {
        let datasets: Vec<Arc<Dataset>> = self
            .files
            .iter()
            .filter_map(|f| f.data().cloned())
            .chain(
                self.library_selection
                    .iter()
                    .filter_map(|id| self.library_data.get(id).cloned()),
            )
            .collect();
        self.countries = self
            .grouping
            .lists(datasets.iter().flat_map(|d| d.active_tags()));
        self.selection_gen += 1;
    }

    /// Selected tags that are available, in display order.
    pub fn selected_tags(&self) -> Vec<Tag> {
        self.countries
            .iter()
            .filter(|t| self.selected.contains(t))
            .collect()
    }

    pub fn toggle_tag(&mut self, tag: Tag, cx: &mut Context<Self>) {
        if !self.selected.remove(&tag) {
            self.selected.insert(tag);
        }
        self.selection_changed(cx);
    }

    pub fn toggle_column(&mut self, column: usize, cx: &mut Context<Self>) {
        let Some((name, tags)) = self.countries.columns().get(column).cloned() else {
            return;
        };
        let select = tags.iter().any(|t| !self.selected.contains(t));
        for tag in &tags {
            if select {
                self.selected.insert(*tag);
            } else {
                self.selected.remove(tag);
            }
        }
        let action = if select { "Selected" } else { "Deselected" };
        self.set_status(format!("{action} {} countries ({name})", tags.len()));
        self.selection_changed(cx);
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        let available: Vec<Tag> = self.countries.iter().collect();
        for tag in available {
            self.selected.remove(&tag);
        }
        self.set_status("Selection cleared.");
        self.selection_changed(cx);
    }

    fn selection_changed(&mut self, cx: &mut Context<Self>) {
        self.selection_gen += 1;
        self.persist_changes();
        cx.notify();
    }

    // ----- graphs --------------------------------------------------------------

    /// Returns the parsed file, re-reading it first if it changed on disk
    /// (the game may still be appending to it).
    fn fresh_dataset(&mut self, slot: usize) -> Result<Arc<Dataset>, String> {
        let path = match &self.files[slot].source {
            None => return Err(format!("Data File {} is not selected.", slot + 1)),
            // Library games never change on disk.
            Some(SlotSource::Library { .. }) => {
                return self.files[slot]
                    .data()
                    .cloned()
                    .ok_or_else(|| format!("Data File {} has no data.", slot + 1));
            }
            Some(SlotSource::File(path)) => path.clone(),
        };
        let stamp = FileStamp::of(&path);
        if let LoadState::Ready {
            data,
            stamp: loaded,
        } = &self.files[slot].state
            && *loaded == stamp
        {
            return Ok(data.clone());
        }
        let data = data::load_file(&path)
            .map(Arc::new)
            .map_err(|e| format!("Failed to read File {}: {e}", slot + 1))?;
        self.files[slot].state = LoadState::Ready {
            data: data.clone(),
            stamp,
        };
        self.refresh_country_lists();
        Ok(data)
    }

    fn groups(&self, selected: &[Tag], by_group: bool) -> Vec<Group> {
        if by_group {
            self.grouping.groups_for(selected)
        } else {
            factions::individual_groups(selected, self.labels())
        }
    }

    /// Why `request` cannot run right now, if it cannot.
    pub fn blocker(&self, request: GraphRequest) -> Option<&'static str> {
        if request.needs_both_files() {
            if self.files.iter().any(|f| f.source.is_none()) {
                return Some("Load both data files to compare them.");
            }
        } else if self.files[0].source.is_none() {
            return Some("Load Data File 1 first.");
        }
        if self.selected_tags().is_empty() {
            return Some("Select at least one country.");
        }
        None
    }

    pub fn generate(&mut self, request: GraphRequest, cx: &mut Context<Self>) {
        let started = Instant::now();
        if let Some(reason) = self.blocker(request) {
            return self.fail(reason, cx);
        }
        let selected = self.selected_tags();
        let slots: &[usize] = if request.needs_both_files() {
            &[0, 1]
        } else {
            &[0]
        };
        let mut datasets = Vec::with_capacity(slots.len());
        for &slot in slots {
            match self.fresh_dataset(slot) {
                Ok(data) => datasets.push(data),
                Err(err) => return self.fail(err, cx),
            }
        }
        let suffixes: &[&str] = if request.needs_both_files() {
            &[" (F1)", " (F2)"]
        } else {
            &[""]
        };
        let sources: Vec<Source<'_>> = datasets
            .iter()
            .zip(suffixes)
            .map(|(dataset, suffix)| Source { dataset, suffix })
            .collect();
        let groups = self.groups(&selected, request.by_group());
        let Some(graph) = analysis::build(&sources, &groups, request.title_suffix()) else {
            return self.fail("No data found for the selected countries.", cx);
        };
        log::info!(
            "Built {:?} graph: {} series x {} dates in {:.2} ms",
            request,
            graph.len(),
            graph.dates.len(),
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.open_graph(graph, cx);
        if self.settings.auto_save {
            for &slot in slots {
                self.save_slot(slot, cx);
            }
        }
    }

    fn open_graph(&mut self, graph: GraphData, cx: &mut Context<Self>) {
        self.set_status(format!("Graph ready: IC{}", graph.title_suffix));
        cx.emit(AppEvent::OpenGraph(Arc::new(graph)));
        cx.notify();
    }

    // ----- game library --------------------------------------------------------

    /// Re-reads the list of stored games.
    pub fn refresh_library(&mut self) {
        let Some(library) = &self.library else { return };
        match library.games().and_then(|g| Ok((g, library.versions()?))) {
            Ok((games, versions)) => {
                self.library_selection
                    .retain(|id| games.iter().any(|g| g.id == *id));
                self.library_games = games;
                self.library_versions = versions;
            }
            Err(err) => log::error!("Could not read the library: {err}"),
        }
    }

    /// Stores a data file in the library on a worker thread, unless it has not
    /// changed since it was last stored.
    fn save_slot(&mut self, slot: usize, cx: &mut Context<Self>) {
        let (Some(library), Some(path)) = (&self.library, self.files[slot].path()) else {
            return;
        };
        let stamp = FileStamp::of(path);
        if self.files[slot].saving || (stamp.is_some() && self.files[slot].saved == stamp) {
            return;
        }
        let db = library.path().to_path_buf();
        let path = path.to_path_buf();
        let version = self.recorded_version();
        self.files[slot].saving = true;
        self.run_bg(
            cx,
            move || {
                Library::open(&db)
                    .and_then(|mut library| library.save_file(&path, &version))
                    .map(|(outcome, _)| outcome)
                    .map_err(|e| e.to_string())
            },
            move |this, result, cx| this.on_saved(slot, stamp, result, cx),
        );
    }

    fn on_saved(
        &mut self,
        slot: usize,
        stamp: Option<FileStamp>,
        result: Result<SaveOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        self.files[slot].saving = false;
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(err) => {
                return self.fail(
                    format!(
                        "Could not save File {} to the game library: {err}",
                        slot + 1
                    ),
                    cx,
                );
            }
        };
        self.files[slot].saved = stamp;
        match outcome {
            SaveOutcome::Added(id) => self.set_status(format!(
                "File {} saved to the game library as game #{id}.",
                slot + 1
            )),
            SaveOutcome::Updated(id) => self.set_status(format!(
                "Game library: game #{id} updated with the latest data from File {}.",
                slot + 1
            )),
            SaveOutcome::Unchanged(id) => {
                log::info!("File {} is already library game #{id}", slot + 1)
            }
        }
        self.on_library_changed(outcome);
    }

    /// Keeps caches and the game list in step after a save.
    fn on_library_changed(&mut self, outcome: SaveOutcome) {
        if matches!(outcome, SaveOutcome::Unchanged(_)) {
            return;
        }
        // Cached decodes of a game that just grew are stale.
        self.library_data.remove(&outcome.id());
        self.refresh_library();
    }

    fn library_dataset(&mut self, id: i64) -> Result<Arc<Dataset>, String> {
        if let Some(data) = self.library_data.get(&id) {
            return Ok(data.clone());
        }
        let library = self
            .library
            .as_ref()
            .ok_or("The game library is not available.")?;
        let data = Arc::new(library.load(id).map_err(|e| e.to_string())?);
        self.library_data.insert(id, data.clone());
        Ok(data)
    }

    pub fn library_name(&self, id: i64) -> String {
        self.library_games
            .iter()
            .find(|g| g.id == id)
            .map_or_else(|| format!("game #{id}"), |g| g.name.clone())
    }

    /// Ticks or unticks a library game (its countries become selectable).
    pub fn toggle_library_game(&mut self, id: i64, cx: &mut Context<Self>) {
        let mut ids = self.library_selection.clone();
        if let Some(i) = ids.iter().position(|x| *x == id) {
            ids.remove(i);
        } else {
            ids.push(id);
        }
        self.set_library_selection(ids, cx);
    }

    pub fn set_library_selection(&mut self, ids: Vec<i64>, cx: &mut Context<Self>) {
        for &id in &ids {
            if let Err(err) = self.library_dataset(id) {
                self.fail(format!("Could not load library game #{id}: {err}"), cx);
            }
        }
        self.library_selection = ids;
        self.refresh_country_lists();
        cx.notify();
    }

    pub fn load_into_slot(&mut self, id: i64, slot: usize, cx: &mut Context<Self>) {
        match self.library_dataset(id) {
            Ok(data) => {
                let name = self.library_name(id);
                self.set_status(format!(
                    "Data File {} is now library game #{id} ({name}).",
                    slot + 1
                ));
                self.toast(
                    ToastKind::Success,
                    format!("\"{name}\" loaded as Data File {}.", slot + 1),
                    cx,
                );
                self.files[slot] = FileSlot {
                    source: Some(SlotSource::Library { id, name }),
                    state: LoadState::Ready { data, stamp: None },
                    saved: None,
                    saving: false,
                };
                self.refresh_country_lists();
                cx.notify();
            }
            Err(err) => self.fail(format!("Could not load library game #{id}: {err}"), cx),
        }
    }

    pub fn save_current_files(&mut self, cx: &mut Context<Self>) {
        let slots: Vec<usize> = (0..2).filter(|&s| self.files[s].path().is_some()).collect();
        if slots.is_empty() {
            return self.toast(
                ToastKind::Info,
                "Load a data file first; only files (not library games) can be saved.",
                cx,
            );
        }
        for slot in slots {
            self.files[slot].saved = None;
            self.save_slot(slot, cx);
        }
    }

    pub fn update_game_details(
        &mut self,
        id: i64,
        name: &str,
        version: &str,
        notes: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(library) = &self.library else { return };
        let Some(game) = self.library_games.iter().find(|g| g.id == id) else {
            return;
        };
        if game.name == name && game.version == version && game.notes == notes {
            return;
        }
        match library.update_details(id, name, version, notes) {
            Ok(()) => {
                self.set_status(format!("Saved changes to \"{name}\"."));
                self.refresh_library();
            }
            Err(err) => self.fail(format!("Could not save changes: {err}"), cx),
        }
        cx.notify();
    }

    pub fn delete_game(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(library) = &self.library else { return };
        match library.delete(id) {
            Ok(()) => {
                self.set_status(format!("Deleted game #{id}."));
                self.library_data.remove(&id);
                self.refresh_library();
                let ids = self.library_selection.clone();
                self.set_library_selection(ids, cx);
            }
            Err(err) => self.fail(format!("Could not delete game #{id}: {err}"), cx),
        }
    }

    pub fn export_game(&mut self, id: i64, cx: &mut Context<Self>) {
        let name = self.library_name(id);
        let stem: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.run_bg(
            cx,
            move || dialogs::save_file("HOI4 game", library::EXPORT_EXTENSION, &stem),
            move |this, path, cx| {
                let (Some(path), Some(library)) = (path, &this.library) else {
                    return;
                };
                match library.export_game(id, &path) {
                    Ok(()) => {
                        let message = format!("Exported \"{name}\" to {}.", path.display());
                        this.set_status(message.clone());
                        this.toast(ToastKind::Success, message, cx);
                    }
                    Err(err) => this.fail(format!("Could not export \"{name}\": {err}"), cx),
                }
            },
        );
    }

    /// Adds games to the library: exports from another library
    /// (`.hoi4game`) and DataCollection output files from earlier games.
    pub fn import_games(&mut self, cx: &mut Context<Self>) {
        self.run_bg(cx, dialogs::pick_imports, |this, paths, cx| {
            if let Some(paths) = paths.filter(|p| !p.is_empty()) {
                this.import_paths(paths, cx);
            }
        });
    }

    fn import_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(library) = &self.library else {
            return self.fail("The game library is not available.", cx);
        };
        let db = library.path().to_path_buf();
        let version = self.recorded_version();
        self.set_status(format!("Importing {} file(s)…", paths.len()));
        cx.notify();
        self.run_bg(
            cx,
            move || {
                let mut library = Library::open(&db).map_err(|e| e.to_string())?;
                let (mut added, mut known, mut failed) = (0, 0, Vec::new());
                for path in &paths {
                    let is_export = path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case(library::EXPORT_EXTENSION));
                    let outcome = if is_export {
                        library.import_game(path)
                    } else {
                        library
                            .save_file(path, &version)
                            .map(|(outcome, _)| outcome)
                    };
                    match outcome {
                        Ok(SaveOutcome::Unchanged(_)) => known += 1,
                        Ok(_) => added += 1,
                        Err(err) => failed.push(format!("{}: {err}", file_name(path))),
                    }
                }
                Ok::<_, String>((added, known, failed))
            },
            |this, result, cx| {
                let (added, known, failed) = match result {
                    Ok(counts) => counts,
                    Err(err) => return this.fail(format!("Could not import: {err}"), cx),
                };
                this.refresh_library();
                if added + known > 0 {
                    let message =
                        format!("Imported {added} game(s); {known} already in the library.");
                    this.set_status(message.clone());
                    this.toast(ToastKind::Success, message, cx);
                }
                if !failed.is_empty() {
                    this.fail(
                        format!("Some files could not be imported: {}", failed.join("; ")),
                        cx,
                    );
                }
            },
        );
    }

    /// Charts the selected countries of several library games against each other.
    pub fn compare_library(&mut self, by_group: bool, from_start: bool, cx: &mut Context<Self>) {
        let started = Instant::now();
        let ids = self.library_selection.clone();
        let selected = self.selected_tags();
        if selected.is_empty() {
            return self.fail(
                "Select the countries to compare on the Theatre page first.",
                cx,
            );
        }
        let mut games = Vec::with_capacity(ids.len());
        for &id in &ids {
            match self.library_dataset(id) {
                Ok(data) => games.push((id, self.library_name(id), data)),
                Err(err) => {
                    return self.fail(format!("Could not load library game #{id}: {err}"), cx);
                }
            }
        }
        // Series are named after their game; the id disambiguates equal names.
        let suffixes: Vec<String> = games
            .iter()
            .map(|(id, name, _)| {
                if games.iter().filter(|(_, other, _)| other == name).count() > 1 {
                    format!(" ({name} #{id})")
                } else {
                    format!(" ({name})")
                }
            })
            .collect();
        let sources: Vec<Source<'_>> = games
            .iter()
            .zip(&suffixes)
            .map(|((_, _, dataset), suffix)| Source { dataset, suffix })
            .collect();
        let groups = self.groups(&selected, by_group);
        let align = if from_start {
            Align::FromStart
        } else {
            Align::Calendar
        };
        let title = format!(" - Library Comparison ({} games)", games.len());
        let Some(graph) = analysis::build_aligned(&sources, &groups, &title, align) else {
            return self.fail(
                "None of the selected games has data for the selected countries.",
                cx,
            );
        };
        log::info!(
            "Built library comparison: {} games, {} series x {} dates in {:.2} ms",
            games.len(),
            graph.len(),
            graph.dates.len(),
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.open_graph(graph, cx);
    }

    /// Datasets the rankings can show, with display names.
    pub fn ranking_sources(&self) -> Vec<(String, Arc<Dataset>)> {
        let mut sources = Vec::new();
        for (i, slot) in self.files.iter().enumerate() {
            if let Some(data) = slot.data() {
                sources.push((format!("Data File {}", i + 1), data.clone()));
            }
        }
        if let Some(data) = &self.live.data {
            sources.push(("Live game".to_owned(), data.clone()));
        }
        for &id in &self.library_selection {
            if let Some(data) = self.library_data.get(&id) {
                sources.push((format!("Library: {}", self.library_name(id)), data.clone()));
            }
        }
        sources
    }

    // ----- settings ------------------------------------------------------------

    /// Changes settings, reacts to what changed and writes them to disk.
    pub fn update_settings(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        change(&mut self.settings);
        if self.settings == before {
            return;
        }
        let now = &self.settings;
        let watch_changed = now.watch_game != before.watch_game;
        let groups_changed = now.use_custom_groups != before.use_custom_groups
            || now.custom_groups != before.custom_groups;
        let labels_changed =
            now.country_names != before.country_names || now.stable_colors != before.stable_colors;
        if now.live_interval_secs != before.live_interval_secs {
            self.live.interval_secs = now.live_interval_secs.max(1);
        }
        if watch_changed {
            if self.settings.watch_game {
                self.watcher = Some(GameWatcher::start(|| {}));
            } else {
                self.watcher = None;
                self.automation = Automation::default();
            }
        }
        if groups_changed {
            self.grouping = grouping_from(&self.settings);
            self.refresh_country_lists();
        }
        if labels_changed {
            self.selection_gen += 1;
        }
        self.save_settings();
        cx.notify();
    }

    /// Re-reads the DLL versions after one was added or removed.
    pub fn reload_versions(&mut self, cx: &mut Context<Self>) {
        let current = self.current_version();
        self.versions = inject::available_versions();
        self.version = current
            .and_then(|v| self.versions.iter().position(|x| *x == v))
            .unwrap_or(0);
        if let Some(game) = &self.automation.game {
            let reported = game.version.as_deref().unwrap_or_default();
            self.automation.dll =
                inject::match_game_version(reported, &self.versions).map(str::to_owned);
            // A DLL for the running game just became available.
            if let Some(dll) = &self.automation.dll
                && self.settings.auto_select_version
                && let Some(i) = self.versions.iter().position(|v| v == dll)
            {
                self.version = i;
            }
        }
        cx.notify();
    }

    /// Remembers version and selection between sessions.
    fn remember_state(&mut self) {
        if let Some(version) = self.current_version() {
            self.settings.version = version;
        }
        if self.persisted_gen != self.selection_gen {
            self.persisted_gen = self.selection_gen;
            let mut selected: Vec<String> = self.selected.iter().map(Tag::to_string).collect();
            selected.sort();
            self.settings.selected_countries = selected;
        }
    }

    fn save_settings(&mut self) {
        if self.settings != self.saved_settings {
            match self.settings.save(&self.settings_path) {
                Ok(()) => self.saved_settings = self.settings.clone(),
                Err(err) => log::error!("Could not save settings: {err}"),
            }
        }
    }

    /// Remembers version and selection and writes settings that changed.
    pub fn persist_changes(&mut self) {
        self.remember_state();
        self.save_settings();
    }
}

fn grouping_from(settings: &Settings) -> Grouping {
    if settings.use_custom_groups {
        Grouping::custom(&settings.custom_groups)
    } else {
        Grouping::builtin()
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Whether `path` is named like a DataCollection output file.
fn is_output_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(game::is_output_name)
}
