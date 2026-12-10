# User guide

Everything HOI4 IC Analyzer can do, from the first start to comparing past campaigns.

The app has one window. The sidebar on the left switches between its pages (**Theatre**,
**Charts**, **Live**, **Library**, **Rankings** and **Settings**) and holds the **HOI4 integration**
card. The status bar at the bottom shows the latest message; **Log** opens the full log.

<p align="center">
  <img src="screenshots/theatre.png" alt="The app window: sidebar on the left, the Theatre page with a loaded data file and the nation picker" width="100%">
</p>

**Contents**

1. [Automatic mode](#1-automatic-mode)
2. [Starting data collection by hand](#2-starting-data-collection-by-hand)
3. [Loading data files](#3-loading-data-files)
4. [Graphs](#4-graphs)
5. [Rankings](#5-rankings)
6. [Exporting](#6-exporting)
7. [Game library](#7-game-library)
8. [Live monitoring](#8-live-monitoring)
9. [Settings](#9-settings)
10. [Storage locations](#10-storage-locations)

---

## 1. Automatic mode

1. **Launch** `HOI4_Analyzer.exe` and leave it open.
2. **Start Hearts of Iron IV** and play.

That's it. The analyzer:

- notices the game and reads its version,
- picks the DataCollection DLL for it,
- starts data collection once the game has loaded (30 seconds by default),
- switches to the **Live** page,
- saves the game in the **Library** while you play, so nothing is lost when you close the game.

Every step can be switched off or adjusted in [Settings](#9-settings). The **HOI4 integration** card
in the sidebar always shows whether HOI4 is running and which DLL is used for its version.

> [!IMPORTANT]
> **New HOI4 version?** Normally there is nothing to do. Versions without a DLL of their own use
> the **Automatic** one, which finds what it needs in the game itself. If it can't make sense of a
> new version, the analyzer tells you and doesn't touch the game. You then need a newer release of
> the analyzer, or a DLL for that version added in **Settings → DataCollection DLLs → Add DLL…**.

## 2. Starting data collection by hand

1. Choose your Hearts of Iron IV version in the **DLL** list of the sidebar's **HOI4 integration**
   card, or **Automatic** if it is not listed.
2. Click **Start data collection** while the game is running.

## 3. Loading data files

DataCollection writes a new file named after the time it started, such as
`output_2026-12-08_03-01-17.txt`, into your **HOI4 game folder** every session. You don't have to
look for it:

- automatic mode and **Start monitoring** on the **Live** page find the newest one and load it as
  Data File 1,
- click **Latest** on the **Data File 1** card of the **Theatre** page to load the newest one, or
- click **Browse** on the **Data File 1** or **Data File 2** card (the dialog opens in the game
  folder with the newest file selected),
- drag one or two files onto the window, or
- pass them on the command line: `HOI4_Analyzer.exe output.txt [second.txt]`.

## 4. Graphs

### Opening a graph

1. **Choose countries.** On the **Theatre** page, click countries to tick them, or use **All** per
   column; **Filter nations…** narrows the list. Countries are shown by name (*German Reich*,
   *Soviet Union*, *United Kingdom*, …) and your choice is remembered. Countries from mods get their
   names from your HOI4 installation.
2. **Open a graph.** The graph opens as a new tab on the **Charts** page.

| Button | Shows |
| --- | --- |
| **Graph Data File 1 → Nations** | One line per ticked country. |
| **Graph Data File 1 → Factions** | Countries added up per faction, or per your own groups (see [Settings](#9-settings)). |
| **Compare File 1 with File 2** | Data File 1 and 2 side by side, per nation or per faction. |

A button that cannot run yet is greyed out; hover it to see why.

### Values

Every graph can show each value the game logs. The daily value is drawn on top and the running
total below.

| Value | Measures |
| --- | --- |
| **Military IC** | Military factory output |
| **Naval IC** | Dockyard output |
| **Civilian IC** | Civilian factory output (DataCollection 1.19.3 and newer; hidden for older files) |

<p align="center">
  <img src="screenshots/graph-hover.png" alt="A nations graph: toolbar, legend, daily plot with the hover readout and the running total below" width="100%">
</p>

### Toolbar

- **Military / Naval / Civilian** switches the value shown.
- **Smoothing** (7 to 90-day average) hides day-to-day noise in the daily values.
- **Share %** shows each line as a percentage of all visible lines, for example the Axis vs Allies
  balance over time. Hide lines in the legend to compare fewer.

<p align="center">
  <img src="screenshots/graph-factions-share.png" alt="Factions graph in Share % mode: Axis, Allies and others as a share of world military IC" width="100%">
</p>

### Mouse controls

| Action | Effect |
| --- | --- |
| Click a country in the legend | Show or hide it for every value |
| Hover a country in the legend | Highlight its line |
| Hover a plot | Read every line's value on that day |
| Drag | Pan |
| Scroll | Zoom |
| Double-click | Reset the view |

Each country keeps the same colour in every graph.

## 5. Rankings

**Rankings** lists every country on one date, ordered by military, naval, civilian or combined
output, with its share of the world total.

- Choose the date with the slider (drag it, or use the arrows; **Latest** jumps to the last day).
- Show that day's value (optionally averaged over several days) or the total so far.
- Pick the data source: Data File 1 or 2, the live game, or games ticked in the library.

<p align="center">
  <img src="screenshots/rankings.png" alt="Rankings of every nation by military IC on one day, with share bars" width="100%">
</p>

## 6. Exporting

Every graph has export buttons at the right of its toolbar:

| Button | Result |
| --- | --- |
| **Export HTML** | One interactive page with every value. Opens in any browser and can be shared. |
| **Export CSV** | The raw numbers (`date, series, metric, daily, cumulative`) for Excel, LibreOffice or pandas. |
| **Save PNG** | An image of the legend and both plots of the current value. |
| **Open in Browser** | The interactive page, right away. |

## 7. Game library

Your games are saved in the **Library** automatically:

- every file you load as Data File 1 or 2 is stored right away,
- while the **Live** page monitors a running game, it is saved every 30 seconds and once more
  when monitoring stops or the app closes.

Open it with **Library** in the sidebar.

<p align="center">
  <img src="screenshots/game-library.png" alt="Library with a saved campaign, its name, version and notes editable in the row" width="100%">
</p>

- **Nothing is stored twice.** Saving `output.txt` again after playing further updates that game
  instead of creating a new entry. A new campaign becomes a new game.
- **At a glance:** every game shows its dates, countries, the top military producer and the total
  military output.
- **Name, version and notes** can be edited directly in the list. New games get the HOI4 version
  selected in the sidebar.
- **Search and version filter** narrow the list, for example to games played on 1.19.4.
- **Actions** on a game: load it as Data File 1 or 2 (**F1**, **F2**), export it as a `.hoi4game`
  file to share with friends, or delete it (you confirm in the row). **Import** adds games others
  exported, and old `output.txt` files from earlier games.
- Games are stored already parsed and compressed, so opening an old game is instant and the
  original `output.txt` is no longer needed.

### Comparing games

1. Tick two or more games in the library.
2. Tick countries on the **Theatre** page (the countries of the ticked games are added there).
3. Press **Nations** or **Factions** at the bottom of the library.

Each line is labelled with its game, for example `German Reich (Game #3)`. Tick
**Align by day since start** to compare games that began at different dates (for example 1936 and
1939).

The library is a single file, `library.sqlite3`, in the app's [data folder](#10-storage-locations).
The folder button in the library's toolbar shows it. Back it up by copying that file.

## 8. Live monitoring

The **Live** page follows the output file DataCollection writes while you play, and switches to the
new one when DataCollection starts another session. Output files of earlier sessions are ignored:
until the new session's file appears (or an existing one is written to again), the page says it is
waiting. Only newly written data is read on each check, so the graphs stay current even late in a
long campaign. With some other file loaded as Data File 1, it follows that file instead.

- Automatic mode starts it for you; otherwise open it and click **Start monitoring**. While it runs,
  a pulsing dot next to **Live** in the sidebar shows it.
- If no countries are ticked, it shows the ten biggest producers.

## 9. Settings

**Settings** in the sidebar holds every option. Changes apply immediately and are remembered.

<p align="center">
  <img src="screenshots/settings.png" alt="Settings page: HOI4 and data collection, DataCollection DLLs" width="100%">
</p>

| Section | Options |
| --- | --- |
| **HOI4 & data collection** | Watch for the game, pick the DLL for its version, start collection automatically (and how long to wait after the game starts), open live monitoring automatically, the folder DataCollection writes its files to (only needed if it is not the game folder). |
| **DataCollection DLLs** | All available versions and where each comes from (built in, added by you, or a `DataCollection` folder next to the app). **Automatic** covers every game version that isn't listed. **Add DLL…** adds a DLL for one game version; the version is read from a file name like `DataCollection_1.19.5.dll`. Added DLLs can be removed again. |
| **Library & live monitoring** | Automatic saving, how often the live file is checked, how often a running game is saved. |
| **Graphs** | Nation names or tags, same colour per country, default smoothing. |
| **Nation groups** | Keep Axis and Allies, or define your own groups (for example multiplayer teams: `Team 1: GER ITA JAP`). Groups decide the columns of the **Theatre** page and what the Factions buttons add up. |
| **Updates** | Check for a new release on start. Only a notice; nothing is downloaded automatically. |

## 10. Storage locations

Settings, the game library and DLLs you added are kept in the app's data folder,
`%LOCALAPPDATA%\HOI4_Analyzer\`:

| File | Contents |
| --- | --- |
| `library.sqlite3` | Game library |
| `settings.json` | Settings |
| `DataCollection/` | DLLs you added |
| `datacollection.log` | What the automatic DLL found and recorded in the last game session. Useful when reporting a problem. |

To keep the library or settings somewhere else, for example in a synced folder, set the environment
variable `HOI4_ANALYZER_LIBRARY` or `HOI4_ANALYZER_SETTINGS` to the full path of the file to use.
