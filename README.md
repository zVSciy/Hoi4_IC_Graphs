<div align="center">

# HOI4 IC Analyzer

**Record, chart and compare the industrial capacity of every country in your Hearts of Iron IV campaigns.**

[![CI](https://github.com/zVSciy/Hoi4_IC_Graphs/actions/workflows/ci.yml/badge.svg)](https://github.com/zVSciy/Hoi4_IC_Graphs/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/zVSciy/Hoi4_IC_Graphs?sort=semver)](https://github.com/zVSciy/Hoi4_IC_Graphs/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6)](#download)

**[Download](#download)** &nbsp;·&nbsp;
**[Quick start](#quick-start)** &nbsp;·&nbsp;
**[User guide](docs/USER_GUIDE.md)** &nbsp;·&nbsp;
**[Build from source](docs/BUILDING.md)**

</div>

<br>

<p align="center">
  <img src="docs/screenshots/graph-countries.png" alt="Military IC of the major powers from 1936 to 1944, 30-day average" width="100%">
</p>

## Features

- **Fully automatic.** Start the app, start HOI4, play. Detection, data collection and live monitoring start by themselves.
- **Graphs per country or faction.** Daily output and running totals for military, naval and civilian IC, with smoothing and share-of-total views.
- **Compare campaigns.** Put two files or any number of saved games side by side, optionally aligned by days since start.
- **Rankings.** Every country on any date, ordered by output, with its share of the world total.
- **Game library.** Every game is saved automatically, compressed and ready to reopen instantly.
- **Export.** Interactive HTML pages, CSV for spreadsheets, or PNG images.
- **Fast.** Written in Rust: the log of a full 1936–1945 campaign (43 MB) is parsed in about 20 ms.

## Download

Download `HOI4_Analyzer-<version>-windows-x64.zip` from the
**[Releases page](https://github.com/zVSciy/Hoi4_IC_Graphs/releases/latest)**, unzip it anywhere and
run `HOI4_Analyzer.exe`. No installation is needed.

- **System:** Windows 10 or 11, 64-bit
- **Game:** Hearts of Iron IV 1.16.4 or newer. New game versions normally work without an update

<details>
<summary><b>Verifying a download</b></summary>

<br>

Every release lists the SHA-256 checksum of each file in `SHA256SUMS.txt`. Compare it with:

```powershell
Get-FileHash .\HOI4_Analyzer-<version>-windows-x64.zip -Algorithm SHA256
```

</details>

> [!TIP]
> Antivirus programs sometimes flag tools that load a DLL into another process. The analyzer only
> loads the DataCollection DLL into `hoi4.exe`, and all of its source code is in this repository,
> so you can [build it yourself](docs/BUILDING.md).

## Quick start

1. **Unzip and start** `HOI4_Analyzer.exe`, and leave it open.
2. **Start Hearts of Iron IV and play.** The analyzer detects the game, starts data collection
   after it has loaded, follows it on the **Live** page and saves the game in the library.
3. **Look at the results.** Tick countries on the **Theatre** page and click **Nations** or
   **Factions**, or open **Rankings** and the **Library** from the sidebar.

> [!IMPORTANT]
> **New HOI4 version?** Normally there is nothing to do: the analyzer finds what it needs in the
> game itself. If an update changes too much, it says so and leaves the game alone instead of
> recording wrong numbers.

Everything else is explained in the **[user guide](docs/USER_GUIDE.md)**.

## Screenshots

Everything happens in one window: the sidebar switches between the pages, and the
**HOI4 integration** card at its foot shows whether the game is running.

### Theatre

Load one or two data files, tick the nations to chart, and generate graphs per nation or per
faction, or compare two files.

<p align="center">
  <img src="docs/screenshots/theatre.png" alt="Theatre page with a loaded data file and the nation picker grouped into Axis, Allies and Other" width="100%">
</p>

### Charts

Every graph opens as a tab: daily output on top, the running total below. Hover a plot to read
every line's value on that day; scroll to zoom and drag to pan.

<p align="center">
  <img src="docs/screenshots/graph-hover.png" alt="Military IC of the major powers with the hover readout for 9 July 1941" width="100%">
</p>

Factions add their members up. **Share %** shows each faction's part of the total, here the Axis
against the Allies over the whole war.

<p align="center">
  <img src="docs/screenshots/graph-factions-share.png" alt="Axis, Allies and others as a share of world military IC, 30-day average" width="100%">
</p>

### Rankings

Every nation on any date, ordered by output, with its share of the world total.

<p align="center">
  <img src="docs/screenshots/rankings.png" alt="Rankings of all nations by military IC on the last day of the campaign" width="100%">
</p>

### Library

Every game is saved automatically and can be renamed, annotated, reopened, compared, exported or
shared.

<p align="center">
  <img src="docs/screenshots/game-library.png" alt="Library with a saved 1936 multiplayer campaign" width="100%">
</p>

### Settings

Automatic data collection, DataCollection DLLs, the library, graphs and nation groups.

<p align="center">
  <img src="docs/screenshots/settings.png" alt="Settings page with the HOI4 and DataCollection DLL sections" width="100%">
</p>

## Building from source

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools. The Rust version is
pinned in `rust-toolchain.toml` and installed automatically.

```powershell
git clone https://github.com/zVSciy/Hoi4_IC_Graphs.git
cd Hoi4_IC_Graphs
cargo run --release
```

See **[docs/BUILDING.md](docs/BUILDING.md)** for prerequisites, feature flags, packaging and
troubleshooting.

## Contributing

Bug reports, ideas and pull requests are welcome.

| Document | What's in it |
| --- | --- |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to report bugs, suggest features and open a pull request |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How the code is organised |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | How we treat each other |
| [SECURITY.md](SECURITY.md) | How to report a vulnerability privately |
| [CHANGELOG.md](CHANGELOG.md) | What changed in each release |

## License

The source code is released under the [MIT License](LICENSE). The prebuilt DataCollection DLLs in
[`DataCollection/`](DataCollection/) ship with the app so it can record data. The automatic one is
built from [`crates/datacollection`](crates/datacollection/); the source code of the older DLLs for
single game versions is not part of this repository.

---

<sub>A fan-made tool, not affiliated with or endorsed by Paradox Interactive. Hearts of Iron IV is a
trademark of Paradox Interactive AB. Data collection loads a DLL into the running game; use it at
your own risk.</sub>
