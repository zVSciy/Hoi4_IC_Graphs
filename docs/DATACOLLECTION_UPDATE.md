# DataCollection.dll – Update auf neue HoI4-Versionen

Anleitung für Claude (Claude Code), um `DataCollection.dll` auf eine neue Hearts-of-Iron-IV-Version zu portieren.
Zuletzt funktionierende Version: **HoI4 1.20.1**.

> **Regel:** Nichts raten. Jeder neue Offset wird aus der neuen `hoi4.exe` hergeleitet und belegt (Byte-Muster, Fundstelle, Anzahl Treffer). Ohne Beleg nicht eintragen, sondern beim User nachfragen.

---

## 1. Was die DLL macht

- Wird in `hoi4.exe` injiziert. In `DllMain` (`DLL_PROCESS_ATTACH`) wird per **MinHook** die Funktion `CGameStateDailyUpdate` gehookt.
- `hk_CGameStateDailyUpdate` läuft bei jedem Tages-Tick:
  1. Datum holen über `GetLongString(*(CGStateDate)+0x460, &out, 1)`.
  2. Ticks, deren Datum `"12:00"` enthält, werden übersprungen. So wird nur einmal pro Tag geschrieben.
  3. Länderliste: `*(CGStateDate) + 0x310` → `CCountry*[]`, Start bei Index 1, Ende beim ersten ungültigen Pointer (`IsBadReadPtr`).
  4. Pro Land die Summen bilden. Die Werte sind Festkommazahlen und werden durch 100000 geteilt:
     - **MIL**: Equipment-Linien mit `!IsNaval`
     - **NAV**: Equipment-Linien mit `IsNaval`
     - **CIV**: Building-Linien
  5. Pro Wert eine Zeile an `output_<YYYY-MM-DD_HH-MM-SS>.txt` anhängen:
     `"<Datum> <Land> <MIL|NAV|CIV> 1 <Wert>"`, gefolgt von 5 leeren Feldern (Trennzeichen ist ein Leerzeichen).
- **Das Ausgabeformat darf sich nicht ändern**, weil das Graph-Tool es einliest.

## 2. Build

- Toolchain: **MinGW-w64 UCRT64, g++ 14.x**, `-std=c++17`, x64, `-shared`, MinHook statisch eingelinkt.
- Zuerst prüfen, ob das Repo ein Build-Skript bzw. eine CMakeLists/Makefile hat, und dieses verwenden.
- Falls der Original-Quellcode fehlt: `main_reconstructed.cpp` wurde aus der 1.20.1-DLL zurückgewonnen. Die Namen sind original, die Logik ist aus dem Disassembly geprüft. Kompiliert wurde sie aber noch nicht, Compile-Fehler sind also möglich.

## 3. Alles, was versionsabhängig ist

### 3a. Modul-Offsets (RVA relativ zu `hoi4.exe`)

| Name | 1.20.1 | Art |
|---|---|---|
| `CGameStateDailyUpdate_offset` | `0x1EAFE0` | Funktion (wird gehookt) |
| `GetLongString_offset` | `0x57B3F0` | Funktion (Datum → String) |
| `CGStateDate_offset` | `0x33E3B30` | globaler Pointer auf GameState |
| `CountryDataBase_offset` | `0x33E5708` | globaler Pointer auf Länder-Datenbank |

### 3b. Struct-Offsets

| Wo | 1.20.1 | Bedeutung |
|---|---|---|
| GameState + `0x460` | Datum | Argument für `GetLongString` |
| GameState + `0x310` | `CCountry**` | Länderliste |
| `CCountry` + `0x08` | `uint32 _Tag` | Index in die CountryDataBase (×32) |
| `CCountry` + `0x18` | `char[3]` | Fallback-Tag (z. B. `GER`) |
| `CCountry` + `0xF68` | `CProductionStatus*` | `sizeof(CCountry) = 0xF70` (wird an `IsValidReadPtr` übergeben) |
| `CProductionStatus` + `0x58` / `0x64` | Equipment-Linien Array / Count | |
| `CProductionStatus` + `0x70` / `0x7C` | Building-Linien Array / Count | |
| ProductionLine + `0x30` | `fixed _vSpeed` (int32, /100000) | Output der Linie |
| EquipmentLine + `0x88` → + `0x408` | `uint64` Flags | `IsNaval`: `flags & 0x80004003C1` |
| CountryDataBase-Eintrag | 32 Byte | Name/Tag |

## 4. Vorgehen bei einer neuen Version

Benötigt werden: die **alte** `hoi4.exe` (1.20.1, als Referenz) und die **neue** `hoi4.exe`. Falls eine fehlt, den User danach fragen. Die exe-Dateien nicht ins Repo committen (`.gitignore`).

### Schritt 1: Funktions-Offsets per Signatur finden
Dafür ein Python-Skript unter `tools/find_offsets.py` schreiben (`pefile` + `capstone`):
1. In der alten exe pro Funktion die ersten ~48 Byte ab dem alten Offset disassemblieren.
2. Daraus ein Muster bauen und alle relativen Teile wildcarden: rel32 von `call`/`jmp`/`jcc`, RIP-relative Displacements, absolute Adressen.
3. Das Muster in der `.text`-Section der neuen exe suchen.
   - **Genau 1 Treffer:** neuer Offset.
   - **0 oder >1 Treffer:** Muster verkürzen oder verlängern, oder über Aufrufer bzw. String-Referenzen gehen.
4. Ergebnis mit Muster, Treffer-Anzahl und Adresse ausgeben.

### Schritt 2: Globale Pointer finden (`CGStateDate`, `CountryDataBase`)
Diese liegen in `.data`, sind also keine Funktionen.
1. In der alten exe eine Funktion suchen, die die Adresse per RIP-relativem `mov`/`lea` referenziert.
2. Diese Funktion per Signatur in der neuen exe finden (wie Schritt 1).
3. An der gleichen Instruktion das Displacement auslesen und daraus die neue RVA berechnen.
4. Mit mindestens 2 unabhängigen Referenzstellen gegenprüfen.

### Schritt 3: Struct-Offsets prüfen
Statisch nur bedingt möglich. In der neuen `CGameStateDailyUpdate` bzw. in Funktionen, die Produktionslinien verarbeiten, nachsehen, ob die gleichen Feld-Offsets (`0x310`, `0xF68`, `0x58`, `0x30` …) noch vorkommen. Bei Änderungen die Fundstelle dokumentieren.
Was sich nicht statisch klären lässt, über den Debug-Modus (Abschnitt 5) zur Laufzeit verifizieren lassen.

### Schritt 4: Eintragen & bauen
- Offsets in der Quelle aktualisieren. Optional zusätzlich eine `offsets_<version>.h` pro Version anlegen.
- DLL bauen und die Exports bzw. Größe auf Plausibilität prüfen.
- Die Tabelle in Abschnitt 3 dieser Datei für die neue Version ergänzen (Spalte hinzufügen, alte stehen lassen).

### Schritt 5: Commit
Ein Commit pro Version, z. B. `DataCollection: Offsets für HoI4 1.xx.x`. Nicht pushen, ohne dass der User getestet hat.

## 5. Testen (macht der User, Claude kann HoI4 nicht starten)

Für den Test `bDebug = true` setzen. Dann ins Debug-Log pro Tag ausgeben: Datum, Anzahl Länder, und für 2–3 große Länder (GER, SOV, USA) die Tags und die MIL/NAV/CIV-Werte.

Checkliste für den User:
- [ ] Spiel startet, kein Crash beim Laden oder beim ersten Tages-Tick
- [ ] Debug-Konsole zeigt plausible Daten (z. B. `1936.1.2`) und Länder-Tags
- [ ] MIL/NAV/CIV für GER stimmen ungefähr mit dem Produktionsfenster im Spiel überein
- [ ] `output_*.txt` hat eine Zeile pro Land, Typ und Tag (nicht doppelt)
- [ ] Graph-Tool liest die Datei ohne Fehler

Falls Werte unsinnig sind (0, riesig, Müll-Tags): Die Struct-Offsets haben sich geändert, also zurück zu Schritt 3.

## 6. Optionale Verbesserung: Pattern-Scanning zur Laufzeit

Statt fester Offsets sucht die DLL die Funktionen und Globals beim Start selbst. Dafür werden die Muster aus Schritt 1/2 in `hoi4.exe` im Speicher gescannt. Wird ein Muster nicht eindeutig gefunden, kein Hook setzen und eine Fehlermeldung ins Log schreiben, statt zu crashen. Damit überleben kleine Patches ohne Neubau. Struct-Offsets bleiben weiterhin manuell.

Nur umsetzen, wenn der User das ausdrücklich will.
