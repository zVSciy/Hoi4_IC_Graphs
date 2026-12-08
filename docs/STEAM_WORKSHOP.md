# Publishing on the Steam Workshop

This guide puts the HOI4 IC Analyzer on the Hearts of Iron IV Steam Workshop as a "mod" whose only
content is a zip of the current Windows build. Subscribers get the zip through Steam, unzip it and
run `HOI4_Analyzer.exe`. The game itself loads nothing from the item.

The Workshop page text is in [STEAM_WORKSHOP_DESCRIPTION.txt](STEAM_WORKSHOP_DESCRIPTION.txt)
(Steam BBCode, ready to paste).

- [Before you start](#before-you-start)
- [1. Build the zip](#1-build-the-zip)
- [2. Pick a thumbnail](#2-pick-a-thumbnail)
- [3. Create the mod in the launcher](#3-create-the-mod-in-the-launcher)
- [4. Put the files in the mod folder](#4-put-the-files-in-the-mod-folder)
- [5. Upload](#5-upload)
- [6. Finish the Workshop page](#6-finish-the-workshop-page)
- [7. Publishing an update](#7-publishing-an-update)
- [Troubleshooting](#troubleshooting)

## Before you start

- **A Steam account that can upload.** Limited accounts (less than USD 5 spent on Steam) cannot
  publish Workshop items.
- **The Steam Workshop Legal Agreement.** Steam shows it the first time you publish; until you
  accept it, the item stays hidden from everyone but you. You can also accept it ahead of time at
  <https://steamcommunity.com/sharedfiles/workshoplegalagreement>.
- **Hearts of Iron IV and the Paradox launcher** installed through Steam.
- **The Rust build tools** from [BUILDING.md](BUILDING.md), or a zip from the
  [Releases page](https://github.com/zVSciy/Hoi4_IC_Graphs/releases/latest).

> [!WARNING]
> The Workshop is meant for game content, and this item ships a program that loads a DLL into
> `hoi4.exe`. Other tools are published this way, but Valve or Paradox can hide or remove the item,
> and some subscribers' antivirus will flag the exe. Say plainly on the page what the program does
> and link the source code (the description file already does both). Do not use Paradox logos or
> game art as if the tool were official.

## 1. Build the zip

Use the same package as a GitHub release, so the Workshop and GitHub downloads are identical.
Set the version you are publishing, then run this from the repository root in PowerShell:

```powershell
$tag = "v3.2.2"                      # the version you are publishing
$env:HOI4_ANALYZER_RELEASE = $tag
cargo build --release --locked

Remove-Item -Recurse -Force workshop-package -ErrorAction SilentlyContinue
New-Item -ItemType Directory workshop-package | Out-Null
Copy-Item target\release\HOI4_Analyzer.exe, README.md, LICENSE workshop-package\
Compress-Archive -Path workshop-package\* -DestinationPath "HOI4_Analyzer-$tag-windows-x64.zip" -Force
Get-FileHash "HOI4_Analyzer-$tag-windows-x64.zip" -Algorithm SHA256
```

Or download `HOI4_Analyzer-<version>-windows-x64.zip` from the Releases page instead; that one
is signed (self-signed) by the release workflow.

Before uploading, unzip it into an empty folder and start the exe once to check that it runs.

> [!TIP]
> Keep the exe inside the zip. The launcher uploads whatever is in the mod folder, and a zip
> avoids file-type filters and makes clear the game is not meant to load it.

## 2. Pick a thumbnail

The Workshop preview image must be a file called **`thumbnail.png`**, under **1 MB**, and square
works best. Five square candidates taken from the app are in
[`workshop/thumbnail-options/`](../workshop/thumbnail-options/) (all under 100 KB):

| File | Shows |
| --- | --- |
| `thumb1_nations.png` | Charts page, military IC of the major powers with the hover readout |
| `thumb2_share.png` | Axis vs. Allies as a share of world military IC |
| `thumb3_rankings.png` | Rankings of every nation on the last day |
| `thumb4_theatre.png` | Theatre page with the nation picker |
| `thumb5_chart_closeup.png` | Close-up of the two charts, no window frame |

Copy the one you like and rename it to `thumbnail.png`:

```powershell
Copy-Item workshop\thumbnail-options\thumb1_nations.png thumbnail.png
```

## 3. Create the mod in the launcher

1. Start the **Paradox launcher** for Hearts of Iron IV.
2. Open **Mods** in the sidebar, then **Upload Mod** and the **Create a mod** tab.
3. Fill in:

   | Field | Value |
   | --- | --- |
   | Name | `HOI4 IC Analyzer` |
   | Version | the app version, e.g. `3.2.2` |
   | Directory | `hoi4_ic_analyzer` |
   | Tags | `Utilities` (or the closest tag offered) |
   | Supported game version | the HOI4 version you tested with, e.g. `1.20.*` |

4. Click **Create**. The launcher creates, in
   `Documents\Paradox Interactive\Hearts of Iron IV\mod\`:
   - `hoi4_ic_analyzer.mod`, which points to the folder, and
   - the folder `hoi4_ic_analyzer\` with a `descriptor.mod` inside.

## 4. Put the files in the mod folder

Copy the zip and the thumbnail into the new folder:

```powershell
$mod = "$env:USERPROFILE\Documents\Paradox Interactive\Hearts of Iron IV\mod\hoi4_ic_analyzer"
Copy-Item "HOI4_Analyzer-$tag-windows-x64.zip", thumbnail.png $mod
Get-ChildItem $mod
```

The folder should now hold exactly three files:

```
hoi4_ic_analyzer\
├── descriptor.mod
├── HOI4_Analyzer-v3.2.2-windows-x64.zip
└── thumbnail.png
```

Open `descriptor.mod` and check that it looks like this (the launcher adds `remote_file_id`
after the first upload; do not add it yourself):

```
version="3.2.2"
tags={
	"Utilities"
}
name="HOI4 IC Analyzer"
picture="thumbnail.png"
supported_version="1.20.*"
```

Add the `picture="thumbnail.png"` line if the launcher left it out.

> [!NOTE]
> If your Windows Documents folder is in OneDrive, the mod folder is under
> `OneDrive\Documents\Paradox Interactive\...` instead.

## 5. Upload

1. In the launcher, go back to **Mods → Upload Mod**, this time the **Upload** tab.
2. Pick **HOI4 IC Analyzer**, choose **Steam Workshop** as the destination.
3. Enter a short description (it is replaced in the next step) and a change note such as
   `First release: v3.2.2`.
4. Accept the agreement and click **Upload**. Wait until the launcher reports that the upload
   finished.

The launcher writes the new Workshop id into `descriptor.mod` as `remote_file_id="…"`. Keep that
line: it is how later uploads update this item instead of creating a new one.

## 6. Finish the Workshop page

Open the item: Steam → **Workshop** → Hearts of Iron IV → **Your Files**, or the link the launcher
shows.

1. **Description:** click **Edit title & description** and paste the whole of
   [STEAM_WORKSHOP_DESCRIPTION.txt](STEAM_WORKSHOP_DESCRIPTION.txt). Steam renders its BBCode
   (`[h1]`, `[list]`, `[url]` …). The limit is 8000 characters; the file is well under it. Click
   **Preview** before saving.
2. **Screenshots:** click **Add/edit images & videos** and upload the PNGs from
   [`workshop/screenshots/`](../workshop/screenshots/). They are numbered in showcase order, one
   per feature: charts, hover readout, factions share, comparing campaigns, rankings, live
   monitoring, library, theatre, zoom, civilian IC, naval IC, export and settings.
3. **Animated GIFs:** the description embeds the GIFs from [`workshop/gifs/`](../workshop/gifs/)
   with `[img]` tags that point to `raw.githubusercontent.com/.../main/workshop/gifs/...`. Steam
   loads them from GitHub, so **push them to `main` before you paste the description**, or the
   page shows broken images. They are 0.8–2 MB each, 960 px wide, recorded from the app at real
   speed:

   | File | Shows |
   | --- | --- |
   | `01-load-and-chart.gif` | Loading the 43 MB campaign and opening the charts |
   | `02-chart-options.gif` | Military/naval/civilian, smoothing, share %, picking nations |
   | `03-factions-share.gif` | Factions chart and share of world output |
   | `04-hover-zoom-pan.gif` | Hover readout, zoom, pan and reset |
   | `05-rankings-over-time.gif` | Dragging the rankings date from 1936 to 1944 |
   | `06-compare-campaigns.gif` | Comparing two library games on one chart |

4. **Visibility:** in the sidebar, set **Visibility** to **Public** (try **Friends only** first if
   you want to test the download).
5. **Test as a subscriber:** subscribe on another account or check the download folder:
   `<Steam library>\steamapps\workshop\content\394360\<item id>\`. The zip should be there and
   unzip to a working exe.
6. **Optional:** add a link to the Workshop item in the main `README.md`.

## 7. Publishing an update

1. Build the new zip ([step 1](#1-build-the-zip)) with the new `$tag`.
2. In the mod folder, **delete the old zip** and copy in the new one, so subscribers get exactly
   one zip.
3. In `descriptor.mod`, raise `version=` (and `supported_version=` if the game updated). Leave
   `remote_file_id` alone.
4. Launcher → **Mods → Upload Mod → Upload**, pick the mod, write a change note (the matching
   section of [CHANGELOG.md](../CHANGELOG.md) works well) and upload.
5. If the page mentions a version number, update it in the description too; the launcher does not
   overwrite the description you pasted.

Steam updates subscribers' copies by itself. Change notes show in the item's **Change Notes** tab.

## Troubleshooting

**The launcher does not list the mod for upload.**
Check that `hoi4_ic_analyzer.mod` exists in the `mod\` folder and that its `path=` points to the
`hoi4_ic_analyzer` folder. Restart the launcher.

**The upload creates a second Workshop item.**
`remote_file_id` was missing from `descriptor.mod`. Unsubscribe from and delete the duplicate in
**Your Files**, put the original id (the number in the item's URL) back into `descriptor.mod`, and
upload again.

**No preview image.**
The file must be named `thumbnail.png`, be under 1 MB and be referenced by
`picture="thumbnail.png"`. Steam caches images for a while; you can also set it on the page with
**Add/edit images & videos**.

**The item says "hidden" or "not visible to the public".**
Accept the Workshop Legal Agreement (see [Before you start](#before-you-start)), then set
**Visibility** to Public.

**Subscribers report an antivirus warning.**
Point them to the source code and the `SHA256SUMS.txt` of the matching GitHub release. Uploading
the zip from the Releases page, not a local build, keeps the hashes identical.
