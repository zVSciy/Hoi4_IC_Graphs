# DataCollection.dll – Updating to new HoI4 versions

Instructions for Claude (Claude Code) on porting `DataCollection.dll` to a new Hearts of Iron IV version.
Last working version: **HoI4 1.20.1**.

> **Rule:** Don't guess. Every new offset must be derived from the new `hoi4.exe` and backed by evidence (byte pattern, location, number of matches). Without evidence, don't enter it; ask the user instead.

---

## 1. What the DLL does

- It is injected into `hoi4.exe`. In `DllMain` (`DLL_PROCESS_ATTACH`), **MinHook** hooks the function `CGameStateDailyUpdate`.
- `hk_CGameStateDailyUpdate` runs on every daily tick:
  1. Get the date via `GetLongString(*(CGStateDate)+0x460, &out, 1)`.
  2. Ticks whose date contains `"12:00"` are skipped, so output is written only once per day.
  3. Country list: `*(CGStateDate) + 0x310` → `CCountry*[]`, starting at index 1 and ending at the first invalid pointer (`IsBadReadPtr`).
  4. Compute the sums per country. The values are fixed-point numbers and are divided by 100000:
     - **MIL**: equipment lines with `!IsNaval`
     - **NAV**: equipment lines with `IsNaval`
     - **CIV**: building lines
  5. Append one line per value to `output_<YYYY-MM-DD_HH-MM-SS>.txt`:
     `"<date> <country> <MIL|NAV|CIV> 1 <value>"`, followed by 5 empty fields (the separator is a space).
- **The output format must not change**, because the graph tool reads it.

## 2. Build

- Toolchain: **MinGW-w64 UCRT64, g++ 14.x**, `-std=c++17`, x64, `-shared`, MinHook linked statically.
- First check whether the repo has a build script or a CMakeLists/Makefile, and use it.
- If the original source code is missing: `main_reconstructed.cpp` was recovered from the 1.20.1 DLL. The names are original and the logic was checked against the disassembly, but it has not been compiled yet, so compile errors are possible.

## 3. Everything that is version-dependent

### 3a. Module offsets (RVA relative to `hoi4.exe`)

| Name | 1.20.1 | Kind |
|---|---|---|
| `CGameStateDailyUpdate_offset` | `0x1EAFE0` | function (gets hooked) |
| `GetLongString_offset` | `0x57B3F0` | function (date → string) |
| `CGStateDate_offset` | `0x33E3B30` | global pointer to the GameState |
| `CountryDataBase_offset` | `0x33E5708` | global pointer to the country database |

### 3b. Struct offsets

| Where | 1.20.1 | Meaning |
|---|---|---|
| GameState + `0x460` | date | argument for `GetLongString` |
| GameState + `0x310` | `CCountry**` | country list |
| `CCountry` + `0x08` | `uint32 _Tag` | index into the CountryDataBase (×32) |
| `CCountry` + `0x18` | `char[3]` | fallback tag (e.g. `GER`) |
| `CCountry` + `0xF68` | `CProductionStatus*` | `sizeof(CCountry) = 0xF70` (passed to `IsValidReadPtr`) |
| `CProductionStatus` + `0x58` / `0x64` | equipment lines array / count | |
| `CProductionStatus` + `0x70` / `0x7C` | building lines array / count | |
| ProductionLine + `0x30` | `fixed _vSpeed` (int32, /100000) | output of the line |
| EquipmentLine + `0x88` → + `0x408` | `uint64` flags | `IsNaval`: `flags & 0x80004003C1` |
| CountryDataBase entry | 32 bytes | name/tag |

## 4. Procedure for a new version

Required: the **old** `hoi4.exe` (1.20.1, as reference) and the **new** `hoi4.exe`. If either is missing, ask the user for it. Don't commit the exe files to the repo (`.gitignore`).

### Step 1: Find function offsets by signature
Write a Python script at `tools/find_offsets.py` for this (`pefile` + `capstone`):
1. In the old exe, disassemble the first ~48 bytes of each function starting at the old offset.
2. Build a pattern from that and wildcard every relative part: rel32 of `call`/`jmp`/`jcc`, RIP-relative displacements, absolute addresses.
3. Search for the pattern in the `.text` section of the new exe.
   - **Exactly 1 match:** that's the new offset.
   - **0 or >1 matches:** shorten or lengthen the pattern, or go through callers or string references.
4. Print the result with the pattern, match count and address.

### Step 2: Find global pointers (`CGStateDate`, `CountryDataBase`)
These live in `.data`, so they are not functions.
1. In the old exe, find a function that references the address via a RIP-relative `mov`/`lea`.
2. Find that function in the new exe by signature (as in step 1).
3. Read the displacement at the same instruction and compute the new RVA from it.
4. Cross-check with at least 2 independent reference sites.

### Step 3: Check struct offsets
Only partly possible statically. In the new `CGameStateDailyUpdate`, or in functions that process production lines, check whether the same field offsets (`0x310`, `0xF68`, `0x58`, `0x30` …) still appear. Document the location of any changes.
Whatever can't be resolved statically has to be verified at runtime via debug mode (section 5).

### Step 4: Update & build
- Update the offsets in the source. Optionally also create an `offsets_<version>.h` per version.
- Build the DLL and sanity-check its exports and size.
- Extend the tables in section 3 of this file for the new version (add a column, keep the old ones).

### Step 5: Commit
One commit per version, e.g. `DataCollection: offsets for HoI4 1.xx.x`. Don't push until the user has tested it.

## 5. Testing (done by the user; Claude can't launch HoI4)

For testing, set `bDebug = true`. Then print to the debug log each day: the date, the number of countries, and for 2–3 large countries (GER, SOV, USA) their tags and MIL/NAV/CIV values.

Checklist for the user:
- [ ] Game starts, no crash while loading or on the first daily tick
- [ ] Debug console shows plausible dates (e.g. `1936.1.2`) and country tags
- [ ] MIL/NAV/CIV for GER roughly match the in-game production window
- [ ] `output_*.txt` has one line per country, type and day (no duplicates)
- [ ] Graph tool reads the file without errors

If values are nonsensical (0, huge, garbage tags): the struct offsets have changed, so go back to step 3.

## 6. Optional improvement: runtime pattern scanning

Instead of fixed offsets, the DLL finds the functions and globals itself at startup by scanning `hoi4.exe` in memory for the patterns from steps 1/2. If a pattern isn't found uniquely, don't set the hook and write an error to the log instead of crashing. This lets small patches work without a rebuild. Struct offsets still have to be maintained manually.

Only implement this if the user explicitly asks for it.
