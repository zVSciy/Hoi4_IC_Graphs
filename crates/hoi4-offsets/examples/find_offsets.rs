//! Shows what DataCollection would use for a `hoi4.exe`, without running it:
//!
//! ```text
//! cargo run -p hoi4-offsets --example find_offsets -- "C:\...\Hearts of Iron IV\hoi4.exe"
//! ```

use std::{path::PathBuf, process::ExitCode, time::Instant};

fn main() -> ExitCode {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if paths.is_empty() {
        eprintln!("usage: find_offsets <hoi4.exe>...");
        return ExitCode::FAILURE;
    }
    let mut ok = true;
    for path in &paths {
        let started = Instant::now();
        match hoi4_offsets::resolve_file(path) {
            Ok(offsets) => println!("{}: {offsets:#x?}", path.display()),
            Err(err) => {
                ok = false;
                println!("{}: {err}", path.display());
            }
        }
        println!("({:.2} s)", started.elapsed().as_secs_f64());
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
