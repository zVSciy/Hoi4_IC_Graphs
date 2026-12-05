//! Saving graphs to disk.

pub mod csv;
pub mod html;

use std::{
    io,
    path::{Path, PathBuf},
};

/// Writes a captured graph image as PNG.
pub fn save_png(image: &image::RgbaImage, path: &Path) -> io::Result<()> {
    image.save(path).map_err(io::Error::other)
}

/// Writes an HTML graph to a fresh file in the temp directory and opens it in
/// the default browser. Returns the file so the caller can delete it later.
pub fn open_in_browser(html: &str, stem: &str) -> io::Result<PathBuf> {
    let path =
        std::env::temp_dir().join(format!("hoi4_analyzer_{}_{stem}.html", std::process::id()));
    std::fs::write(&path, html)?;
    open::that_detached(&path)?;
    Ok(path)
}
