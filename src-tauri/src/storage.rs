//! Reading and writing the app's own small files.
//!
//! Everything lives in one folder, `%APPDATA%\com.baymax.desktoppet\`. File
//! names are fixed constants chosen by the code, never by the page or by file
//! contents, so nothing here can be steered to another location.

use std::fs;
use std::path::PathBuf;

use tauri::{AppHandle, Manager};

fn file_path(app: &AppHandle, name: &str) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|dir| dir.join(name))
}

/// Reads one of the app's files as text. Returns `None` if it is missing,
/// not a regular file, larger than `max_bytes`, or not valid UTF-8. Callers
/// must treat the contents as untrusted: the file may have been edited.
pub fn read(app: &AppHandle, name: &str, max_bytes: u64) -> Option<String> {
    let path = file_path(app, name)?;
    match fs::metadata(&path) {
        Ok(info) if info.is_file() && info.len() <= max_bytes => {}
        _ => return None,
    }
    fs::read_to_string(&path).ok()
}

/// Writes one of the app's files. Failure is never fatal: the pet simply
/// forgets that piece of information next time.
pub fn write(app: &AppHandle, name: &str, text: &str) {
    let Some(path) = file_path(app, name) else {
        return;
    };
    if let Some(dir) = path.parent() {
        if fs::create_dir_all(dir).is_err() {
            return;
        }
    }
    // Write to a temporary file first so a crash mid-write cannot leave a
    // half-written file behind.
    let temporary = path.with_extension("tmp");
    if fs::write(&temporary, text).is_ok() && fs::rename(&temporary, &path).is_err() {
        let _ = fs::remove_file(&temporary);
    }
}
