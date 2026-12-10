//! The DLL the app loads into Hearts of Iron IV to record every country's
//! industrial output once per game day.
//!
//! It is not tied to a game version. When it is loaded it looks up everything
//! it needs in the running game's code (see [`hoi4_offsets`]) and only then
//! hooks the daily update. If anything is missing or ambiguous it changes
//! nothing, writes the reason to its log and refuses to load, which the app
//! reports.
#![cfg(windows)]

mod memory;
mod record;

use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io::Write,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
};

use hoi4_offsets::{Image, Offsets};
use minhook::MinHook;
use windows_sys::Win32::{
    Foundation::{HMODULE, SYSTEMTIME},
    System::{
        LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime,
        SystemServices::DLL_PROCESS_ATTACH,
    },
};

use record::Day;

/// The game's daily update takes the game state and nothing else. The other
/// registers are passed on so that an additional argument in a later version
/// would not get lost.
type DailyUpdate = unsafe extern "system" fn(*mut c_void, usize, usize, usize) -> usize;

static OFFSETS: OnceLock<Offsets> = OnceLock::new();
static ORIGINAL: OnceLock<DailyUpdate> = OnceLock::new();
static RECORDER: Mutex<Recorder> = Mutex::new(Recorder {
    file: None,
    days: 0,
    failures: 0,
});

/// # Safety
/// Called by Windows only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(_: HMODULE, reason: u32, _: *mut c_void) -> i32 {
    if reason != DLL_PROCESS_ATTACH {
        return 1;
    }
    let started = catch_unwind(start).unwrap_or_else(|_| Err("internal error".into()));
    match started {
        Ok(()) => 1,
        Err(err) => {
            log(&format!("Data collection was not started: {err}"));
            0
        }
    }
}

fn start() -> Result<(), String> {
    log_start();
    // SAFETY: null is the program itself, which is always loaded.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let offsets = scan(base)?;
    log(&format!("Found in this version of the game: {offsets:x?}"));
    OFFSETS.set(offsets).map_err(|_| "already started")?;

    let target = (base + offsets.daily_update as usize) as *mut c_void;
    // SAFETY: the target is the start of a function in the game with the
    // signature of `DailyUpdate`, and stays loaded as long as the process.
    unsafe {
        let original = MinHook::create_hook(target, daily_update as *mut c_void)
            .map_err(|e| format!("could not hook the daily update: {e:?}"))?;
        // Set before the hook can run.
        ORIGINAL
            .set(std::mem::transmute::<*mut c_void, DailyUpdate>(original))
            .map_err(|_| "already started")?;
        MinHook::enable_hook(target)
            .map_err(|e| format!("could not hook the daily update: {e:?}"))?;
    }
    log("Data collection started.");
    Ok(())
}

/// Looks up everything in the program mapped at `base`. Works on a copy,
/// because the game keeps running meanwhile.
fn scan(base: usize) -> Result<Offsets, String> {
    let headers = memory::read_many::<u8>(base, 0x1000).ok_or("the game is unreadable")?;
    let size = hoi4_offsets::image_size(&headers).ok_or("the game is not a 64-bit program")?;
    let image = memory::read_many::<u8>(base, size).ok_or("the game is unreadable")?;
    Image::from_mapped(image)
        .and_then(|image| hoi4_offsets::resolve(&image))
        .map_err(|e| e.to_string())
}

unsafe extern "system" fn daily_update(
    game_state: *mut c_void,
    b: usize,
    c: usize,
    d: usize,
) -> usize {
    // A panic must not reach the game.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(offsets) = OFFSETS.get() {
            RECORDER
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .day(game_state as usize, offsets);
        }
    }));
    match ORIGINAL.get() {
        // SAFETY: the original function with its original arguments.
        Some(original) => unsafe { original(game_state, b, c, d) },
        None => 0,
    }
}

struct Recorder {
    /// Created with the first data, so a session without any leaves no file.
    file: Option<File>,
    days: u32,
    failures: u32,
}

impl Recorder {
    fn day(&mut self, game_state: usize, offsets: &Offsets) {
        match record::record(game_state, offsets) {
            Ok(Day::Skip) => {}
            Ok(Day::Lines { text, .. }) if text.is_empty() => {}
            Ok(Day::Lines {
                text,
                date,
                countries,
                unreadable,
            }) => {
                if let Err(err) = self.write(&text) {
                    return self.fail(&format!("could not write the output file: {err}"));
                }
                self.days += 1;
                // Enough to check the numbers against the game's production
                // window, without growing with the length of the game.
                if self.days <= 3 {
                    log(&format!(
                        "{date}: {countries} countries, {unreadable} unreadable"
                    ));
                    for line in text.lines().filter(|line| {
                        ["GER", "SOV", "USA"]
                            .iter()
                            .any(|t| line.contains(&format!(" {t} ")))
                    }) {
                        log(line.trim_end());
                    }
                }
            }
            Err(err) => self.fail(&err),
        }
    }

    fn fail(&mut self, reason: &str) {
        self.failures += 1;
        if self.failures <= 3 {
            log(&format!("A day was not recorded: {reason}"));
        }
    }

    fn write(&mut self, text: &str) -> std::io::Result<()> {
        if self.file.is_none() {
            let path = output_path();
            log(&format!("Writing to {}", path.display()));
            self.file = Some(OpenOptions::new().create(true).append(true).open(path)?);
        }
        match &mut self.file {
            // One write per day: the app may read the file at any time.
            Some(file) => file.write_all(text.as_bytes()),
            None => Ok(()),
        }
    }
}

fn local_time() -> SYSTEMTIME {
    let mut now = SYSTEMTIME::default();
    // SAFETY: plain out pointer.
    unsafe { GetLocalTime(&mut now) };
    now
}

/// `output_<date>_<time>.txt` next to `hoi4.exe`, where the app looks for it.
fn output_path() -> PathBuf {
    let t = local_time();
    let name = format!(
        "output_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}.txt",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(&name)))
        .unwrap_or_else(|| name.into())
}

/// `datacollection.log` in the app's data folder.
fn log_path() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("HOI4_Analyzer");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("datacollection.log"))
}

/// Starts a new log: only the last session matters.
fn log_start() {
    if let Some(path) = log_path() {
        let _ = std::fs::write(path, "");
    }
    log(&format!("DataCollection {}", env!("CARGO_PKG_VERSION")));
}

fn log(message: &str) {
    let t = local_time();
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {message}\r\n",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    if let Some(path) = log_path()
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};

    /// Maps the real game (without running it), scans it in memory and hooks
    /// its daily update:
    ///
    /// ```text
    /// $env:HOI4_EXE = "C:\...\hoi4.exe"
    /// cargo test -p datacollection -- --ignored
    /// ```
    #[test]
    #[ignore = "needs the game, set HOI4_EXE"]
    fn works_on_the_real_game() {
        let path = PathBuf::from(std::env::var_os("HOI4_EXE").expect("HOI4_EXE is not set"));
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: maps the file without running any of its code.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                DONT_RESOLVE_DLL_REFERENCES,
            )
        };
        assert!(!module.is_null(), "{}", std::io::Error::last_os_error());
        let base = module as usize;
        let offsets = scan(base).unwrap();
        assert_eq!(Ok(offsets), hoi4_offsets::resolve_file(&path));

        let target = base + offsets.daily_update as usize;
        let before = memory::read::<[u8; 16]>(target).unwrap();
        // SAFETY: nothing calls the function in this process.
        let original = unsafe {
            let original =
                MinHook::create_hook(target as *mut c_void, daily_update as *mut c_void).unwrap();
            MinHook::enable_hook(target as *mut c_void).unwrap();
            original
        };
        let hooked = memory::read::<[u8; 16]>(target).unwrap();
        assert_eq!(hooked[0], 0xe9, "starts with a jump to the hook");
        // The replaced instructions continue in the trampoline.
        let moved = memory::read::<[u8; 5]>(original as usize).unwrap();
        assert_eq!(moved, before[..5]);
        // SAFETY: as above.
        unsafe { MinHook::disable_hook(target as *mut c_void) }.unwrap();
        assert_eq!(memory::read::<[u8; 16]>(target), Some(before));
    }
}
