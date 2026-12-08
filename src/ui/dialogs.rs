//! Native file pickers. They block, so call them from a background task
//! (see `AppState::run_bg`), never on the UI thread.
//!
//! Each dialog runs on a thread of its own. gpui's background executor uses
//! the Windows thread pool, whose threads are already in COM's
//! multithreaded apartment; the file dialog needs a single-threaded one, and
//! there rfd fails to start it and returns `None` as if it were cancelled.

use std::path::PathBuf;

use rfd::FileDialog;

/// Runs `dialog` on a fresh thread, where it can set up the COM apartment it
/// needs, and waits for it.
fn on_own_thread<T: Send + 'static>(
    dialog: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    match std::thread::Builder::new()
        .name("file-dialog".into())
        .spawn(dialog)
    {
        Ok(handle) => handle.join().ok().flatten(),
        Err(err) => {
            log::error!("Could not start the file dialog: {err}");
            None
        }
    }
}

/// Opens in the HOI4 folder (where DataCollection writes its
/// `output_<date>_<time>.txt` files) when found, with the newest one selected.
pub fn open_data_file(title: &str) -> Option<PathBuf> {
    let title = title.to_owned();
    on_own_thread(move || {
        let mut dialog = FileDialog::new();
        if let Some(dir) = crate::game::install_dir() {
            if let Some(name) = crate::game::newest_output(&dir, None)
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            {
                dialog = dialog.set_file_name(name);
            }
            dialog = dialog.set_directory(dir);
        }
        dialog
            .set_title(title)
            .add_filter("Text files", &["txt"])
            .add_filter("Log files", &["log"])
            .add_filter("All files", &["*"])
            .pick_file()
    })
}

/// The folder DataCollection writes its output files to; starts in the HOI4
/// folder when found.
pub fn pick_output_folder() -> Option<PathBuf> {
    on_own_thread(|| {
        let mut dialog = FileDialog::new();
        if let Some(dir) = crate::game::install_dir() {
            dialog = dialog.set_directory(dir);
        }
        dialog
            .set_title("Folder DataCollection writes its output files to")
            .pick_folder()
    })
}

pub fn save_file(filter_name: &str, extension: &str, default_stem: &str) -> Option<PathBuf> {
    let (filter_name, extension) = (filter_name.to_owned(), extension.to_owned());
    let file_name = format!("{default_stem}.{extension}");
    on_own_thread(move || {
        let path = FileDialog::new()
            .set_title("Save")
            .add_filter(filter_name, &[extension.as_str()])
            .set_file_name(file_name)
            .save_file()?;
        // Ensure the extension even if the user typed a bare name.
        Some(if path.extension().is_some() {
            path
        } else {
            path.with_extension(extension)
        })
    })
}

pub fn pick_dll() -> Option<PathBuf> {
    on_own_thread(|| {
        FileDialog::new()
            .set_title("Select a DataCollection DLL")
            .add_filter("DLL", &["dll"])
            .pick_file()
    })
}

/// Games exported from a library (`.hoi4game`) and DataCollection output
/// files (`.txt`), for adding to the library.
pub fn pick_imports() -> Option<Vec<PathBuf>> {
    on_own_thread(|| {
        let mut dialog = FileDialog::new();
        if let Some(dir) = crate::game::install_dir() {
            dialog = dialog.set_directory(dir);
        }
        dialog
            .set_title("Import games")
            .add_filter(
                "Games and output files",
                &[crate::library::EXPORT_EXTENSION, "txt"],
            )
            .add_filter("HOI4 game", &[crate::library::EXPORT_EXTENSION])
            .add_filter("Output files", &["txt"])
            .add_filter("All files", &["*"])
            .pick_files()
    })
}
