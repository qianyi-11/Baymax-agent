//! Only one Baymax at a time.
//!
//! Opening the app a second time used to start a second pet. Two copies would
//! share one settings file and one token-count file and write over each
//! other, and two identical pets on screen is confusing. So the second copy
//! brings the first one into view and exits.
//!
//! This uses a named Windows mutex: a marker that exists for as long as the
//! first copy is running. Nothing is written to disk and no network port is
//! opened. The marker is per Windows sign-in session, so another user on the
//! same PC can still run their own Baymax.

/// Development builds use their own marker, so a build under test can run
/// beside the installed app.
#[cfg(windows)]
const MARKER: &str = if cfg!(debug_assertions) {
    "Local\\BaymaxDesktopPet.single-instance.development"
} else {
    "Local\\BaymaxDesktopPet.single-instance"
};

/// Returns true if this is the only copy running (and marks it as such for
/// the rest of its life). Returns false if another copy already is; in that
/// case the other copy's pet has been shown.
#[cfg(windows)]
pub fn claim() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = MARKER.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `name` is a valid NUL-terminated UTF-16 string that outlives the
    // call; a null attributes pointer means default security.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    // SAFETY: reads this thread's last error, set by the call just above.
    let already_running = !handle.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;

    // The handle is deliberately never closed: Windows removes the marker
    // when this process exits, which is exactly how long it should exist.
    // If the marker could not be created at all, carry on: better two pets
    // than none.
    if already_running {
        show_the_running_pet();
        return false;
    }
    true
}

#[cfg(not(windows))]
pub fn claim() -> bool {
    true
}

/// Makes the already-running pet visible, in case it was hidden to the tray.
#[cfg(windows)]
fn show_the_running_pet() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, ShowWindow, SW_SHOWNOACTIVATE};

    let class: Vec<u16> = "Tauri Window".encode_utf16().chain(std::iter::once(0)).collect();
    let title: Vec<u16> = "Baymax".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: both strings are valid NUL-terminated UTF-16 that outlive the
    // calls; a null window handle is checked before use.
    unsafe {
        let window = FindWindowW(class.as_ptr(), title.as_ptr());
        if !window.is_null() {
            ShowWindow(window, SW_SHOWNOACTIVATE);
        }
    }
}
