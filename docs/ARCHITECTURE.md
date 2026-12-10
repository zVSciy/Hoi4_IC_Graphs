# Architecture

A map of the code for contributors. Each module also starts with a doc comment
(`cargo doc --open` renders them).

## The big picture

```text
 HOI4 (Windows)                         HOI4 IC Analyzer
┌──────────────────────┐   output.txt   ┌───────────────────────────────────────────────┐
│ hoi4.exe             │ ─────────────► │ data::parser → data::accumulator → Dataset    │
│  └ DataCollection DLL│  one line per  │        │                         │            │
└──────────────────────┘  country/day   │        ▼                         ▼            │
          ▲                             │ live (follows the file)   library (SQLite)    │
          │ inject::inject (Windows)    │        │                         │            │
          └──────────────────────────── │        └──────────► analysis ◄───┘            │
                                        │                        │                      │
                                        │            ui (gpui)   ▼   export (HTML/CSV)  │
                                        └───────────────────────────────────────────────┘
```

1. **Collect (Windows only).** `inject` finds `hoi4.exe`, picks the DataCollection DLL made for
   the running game version, or the automatic one if there is none, and loads it into the game with
   `LoadLibraryW`. The automatic DLL works out the game's addresses itself; `inject` checks on disk
   that this succeeds before it touches the game. The DLL appends lines
   like `DLL: 12:00, 1 January, 1936 GER MIL 12 34.50` (time, date, tag, metric, units, IC) to a
   new `output_<date>_<time>.txt` in the game folder each session; `game::newest_output` finds the
   current one, skipping files an `OutputSnapshot` taken before injection shows were already there
   and unchanged, and `live::LiveMonitor` switches to a newer one when it appears.
2. **Parse.** `data::parser` is a hand-written single-pass parser (no regex, no allocations per
   line). `data::accumulator` sums the records into a grid of countries × days, and
   `data::Dataset` is the immutable result.
3. **Store.** `library` keeps every dataset in a SQLite database, compressed with the compact
   binary format in `library::codec`, so old games open without re-parsing. `live` follows a file
   that is still being written and only reads the new bytes.
4. **Analyse.** `analysis` turns one or more datasets into daily and cumulative series per
   country or group (`analysis::factions`: Axis/Allies or user-defined groups, names, colours).
5. **Show.** `ui` is the GPUI front end: one window with a sidebar of pages (Theatre, Charts,
   Live, Library, Rankings, Settings) over a shared `AppState` model. `export` writes the same
   series as interactive HTML (Plotly), CSV or PNG.

## Modules

| Module | Responsibility |
| --- | --- |
| `main.rs` | Entry point: logger, crash dialog, command-line files, starts the UI. |
| `analysis` | Datasets → plottable series; `factions` for groups, labels and stable colours; `rankings` for one-day league tables. |
| `countries` | Built-in English country names, one per tag (generated table, sorted by tag). |
| `data` | Output-file format: `parser`, `accumulator`, `dataset`, `date` (days as integers), `tag` (country tags packed in a `u64`). |
| `export` | CSV, standalone HTML and PNG export. |
| `game` | The HOI4 installation: Steam library lookup, game version, country names (built-in table plus the game's localisation), `GameWatcher` for game start/exit. |
| `inject` | DLL catalogue (user-added, next to the executable, embedded) and injection. `win` holds the Win32 code; `embedded` the DLLs compiled in by `build.rs`. |
| `library` | SQLite game library and its binary `codec`. |
| `live` | Incremental reading of a growing file. |
| `logging` | Logger for stderr and the in-app log viewer. |
| `paths` | The app's data folder (`%LOCALAPPDATA%\HOI4_Analyzer`). |
| `settings` | User settings, stored as JSON. |
| `theme` | Colours shared by the native UI and the HTML export. |
| `ui` | GPUI front end: `state` (the `AppState` model and its background work), `shell` (title bar, sidebar, status bar, log drawer, toasts), `pages/*` (one view per page), `chart` (canvas-painted charts), `widgets`, `text_input`, `theme`, `icons`, `anim` (tweens and easing), `axis` (tick layout), `capture` (PNG export), `dialogs`. |
| `update` | Release check against the GitHub API (release builds only, notice only). |

Two more crates are in the same workspace:

| Crate | Responsibility |
| --- | --- |
| `crates/hoi4-offsets` | Finds the functions and struct offsets DataCollection needs in any `hoi4.exe`. Used by the DLL and by `inject`. |
| `crates/datacollection` | The automatic DataCollection DLL. Built separately with `tools/build-datacollection.ps1`; the result is committed. |

How they work and what to do when a game update breaks them is described in
[DATACOLLECTION_UPDATE.md](DATACOLLECTION_UPDATE.md).

## Build script

[`build.rs`](../build.rs):

- compresses `DataCollection/*.dll` (and `AdminMenu/*.dll` with the `admin-menu` feature) with
  zstd and generates the table that `inject::embedded` includes. Windows targets only.
- embeds the icon and version info into the Windows executable.

## Platform-specific code

The analyzer targets Windows only. Direct Win32 calls are kept in a few places, behind
`#[cfg(windows)]`:

- `inject::win`: process enumeration and `LoadLibraryW` injection, used by
  `inject::running_game` and `inject::inject`.
- `logging`: `GetLocalTime` for log timestamps.
- `build.rs`: icon and version resource of the executable (`winresource`).

## Conventions

- `cargo fmt` formatting, `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Unit tests live next to the code (`#[cfg(test)] mod tests`).
- No panics on user data: malformed lines are counted and skipped, unreadable files produce a
  message in the UI.
- User-facing text is plain English and tells the user what to do next.
