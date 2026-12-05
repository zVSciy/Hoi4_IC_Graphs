//! Native file pickers. They block, so call them from a background task
//! (see `AppState::run_bg`), never on the UI thread.

use std::path::PathBuf;

use rfd::FileDialog;

/// Opens in the HOI4 folder (where DataCollection writes `output.txt`) when found.
pub fn open_data_file(title: &str) -> Option<PathBuf> {
    let mut dialog = FileDialog::new();
    if let Some(dir) = crate::game::install_dir() {
        dialog = dialog.set_directory(dir);
    }
    dialog
        .set_title(title)
        .add_filter("Text files", &["txt"])
        .add_filter("Log files", &["log"])
        .add_filter("All files", &["*"])
        .pick_file()
}

pub fn save_file(filter_name: &str, extension: &str, default_stem: &str) -> Option<PathBuf> {
    let path = FileDialog::new()
        .set_title("Save")
        .add_filter(filter_name, &[extension])
        .set_file_name(format!("{default_stem}.{extension}"))
        .save_file()?;
    // Ensure the extension even if the user typed a bare name.
    Some(if path.extension().is_some() {
        path
    } else {
        path.with_extension(extension)
    })
}

pub fn pick_dll() -> Option<PathBuf> {
    FileDialog::new()
        .set_title("Select a DataCollection DLL")
        .add_filter("DLL", &["dll"])
        .pick_file()
}
