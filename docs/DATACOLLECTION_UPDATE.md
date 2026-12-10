# DataCollection DLL and new HOI4 versions

How the DataCollection DLL finds its way around a new Hearts of Iron IV version, and what to do
when it can't. Written for maintainers, and for Claude Code working on this repository.

Last verified against: **HOI4 1.20.2** (statically, see [Testing](#6-testing)).

> **Rule:** Don't guess. Every offset must be derived from the new `hoi4.exe` and backed by
> evidence (what was searched for, where it was found, how many matches agree). Without evidence,
> don't enter it; ask the user instead. A wrong offset crashes the game or, worse, records
> plausible but wrong numbers.

## 1. Which DLL is used

| File in `DataCollection/` | Source | Works with |
| --- | --- | --- |
| `DataCollection_<version>.dll` | Closed, older C++ builds with fixed offsets | Exactly that game version |
| `DataCollection_auto.dll` | [`crates/datacollection`](../crates/datacollection/) | Every version it can make sense of |

`inject::match_game_version` prefers the DLL made for the running version and uses the automatic
one for all others. **A normal game update needs no work and no new DLL.**

Before the automatic DLL is injected, the app runs the same search on `hoi4.exe` on disk
(`inject::check_game`). If something can't be found for certain, nothing is injected, the game is
left alone and the user sees the reason.

## 2. What the DLL does

1. `DllMain` calls `hoi4_offsets::resolve` on the loaded `hoi4.exe` (about 0.4 s). On failure it
   writes the reason to the log and refuses to load; no hook is set.
2. MinHook hooks the game's daily update.
3. On each update it reads the date and skips the noon tick, so each day is written once.
4. For every country it adds up the output of its production lines. Values are fixed-point numbers
   with 5 decimals:
   - **MIL**: equipment lines that are not ships
   - **NAV**: equipment lines that are ships (category flags `& 0x80004003C1`)
   - **CIV**: building lines
5. It appends one line per value to `output_<YYYY-MM-DD_HH-MM-SS>.txt` next to `hoi4.exe`:
   `<date> <country> <MIL|NAV|CIV> 1 <value>` followed by spaces.

**The output format must not change**, because the app's parser reads it. The only intended
difference from the older DLLs is that month names are always English; those used the game's
language, and the parser doesn't know, for example, the German *Mär* or *Okt*.

Memory is read through `ReadProcessMemory`, so a wrong pointer gives an unreadable value instead
of a crash.

## 3. How each offset is found

[`crates/hoi4-offsets`](../crates/hoi4-offsets/) derives everything from the code in `hoi4.exe`.
It starts from texts that Paradox leaves in release builds (profiler labels and assertions), which
survive recompiling far better than byte patterns. Where one place is not proof enough, all places
that use a field vote, and the winner needs at least three times as many votes as the runner-up.

| What | 1.20.1 | 1.20.2 | Anchor | Evidence in 1.20.2 |
| --- | --- | --- | --- | --- |
| Daily update (function) | `0x1EAFE0` | `0x1EB200` | `gamestate.daily` | Used by exactly 1 function |
| GameState (global pointer) | `0x33E3B30` | `0x33EE030` | Date arithmetic `date - 5000·8760` | 93 votes to 2 |
| GameState → date | `0x460`¹ | `0x468` | Same places | 93 votes to 2 |
| GameState → countries | `0x310` | `0x310` | `OutCountries[ i ]->GetCountryTag().GetIndex() == i` | Arguments of that function's only caller |
| GameState → country tags | not used | `0x358` | Same call | Confirmed by the game's own tag lookup |
| Production status → equipment lines | `0x58` | `0x58` | `production.daily_serial` | First of two neighbouring arrays |
| Production status → building lines | `0x70` | `0x70` | Same function | Second of the two arrays |
| Country → production status | `0xF68` | `0xF68` | All users of the equipment lines | 35 votes to 2; building lines agree, 16 to 9 |
| Line → output | `0x30`, 4 bytes | `0x30`, **8 bytes** | `vSpeed >= 0_fixed` | 3 of 3 uses agree |
| Line → equipment | `0x88` | `0x88` | Checks against the ship flags `0x80004003C1` | Votes of the code in front of those checks |
| Equipment → category flags | `0x408` | **`0x410`** | Same checks | Getter and direct checks agree |

¹ The argument the older DLLs passed to the game's date formatter. The automatic DLL reads the
date value itself.

The last two changes show why struct offsets are derived as well: with 1.20.1's `0x408`, the DLL
would still have run on 1.20.2 but mixed up MIL and NAV.

To see the result for any `hoi4.exe`, without starting the game:

```powershell
cargo run --release -p hoi4-offsets --example find_offsets -- "C:\path\to\hoi4.exe"
```

## 4. When a new version is refused

The app reports, for example, *Automatic data collection does not support this version of HOI4:
could not find the daily update*. Then:

1. Run `find_offsets` on the new exe. It names the first value that can't be established.
2. Find out what changed, with both exes if possible: is the text gone, does another function use
   it as well, or did the code around it change? Ask the user for an exe that is missing.
   **Don't commit exe files.**
3. Change that search in [`resolve.rs`](../crates/hoi4-offsets/src/resolve.rs). Look for another
   anchor instead of lowering the number of votes required, and never enter a fixed offset.
4. Check that older exes you have still give the same result.
5. Cover the new pattern in [`tests/synthetic.rs`](../crates/hoi4-offsets/tests/synthetic.rs),
   which builds small fake exes, and add a column to the table above.
6. Build the DLL (next section).

If the numbers are wrong although nothing was refused, the *meaning* of a field has changed. This
can't be detected automatically; compare with the game as described under
[Testing](#6-testing).

## 5. Building the DLL

After any change to `crates/datacollection` or `crates/hoi4-offsets`:

```powershell
cargo test -p hoi4-offsets -p datacollection
tools\build-datacollection.ps1
```

The script replaces `DataCollection\DataCollection_auto.dll`, which is committed like the other
DLLs, so building the app doesn't build it. Don't skip this step: the app checks the game with the
current `hoi4-offsets`, and an outdated DLL could decide differently.

One more test runs against a real exe. It maps the file without running it, searches it in memory,
and sets and removes the hook:

```powershell
$env:HOI4_EXE = "C:\path\to\hoi4.exe"
cargo test -p datacollection -- --include-ignored
```

Commit code and DLL together, and don't push until the user has tested it.

## 6. Testing

Only a real game shows that the numbers are right, and Claude can't launch HOI4. The DLL writes a
log for each session to `%LOCALAPPDATA%\HOI4_Analyzer\datacollection.log`. It contains the offsets
found, the path of the output file, the values of GER, SOV and USA for the first three days, and
any failure.

- [ ] The game starts, with no crash while loading or on the first day
- [ ] The log shows the right date and plausible values
- [ ] MIL, NAV and CIV for one country roughly match its production window
- [ ] A country that is building ships has NAV above 0, and its MIL doesn't include them
- [ ] `output_*.txt` has one line per country, type and day
- [ ] The Live page shows the game
