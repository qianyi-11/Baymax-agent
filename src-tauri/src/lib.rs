mod assistant;
mod chat_window;
mod claude_usage;
mod click_through;
mod events;
mod gemini;
mod glance_window;
mod menu;
mod screen_time;
mod secrets;
mod settings;
mod single_instance;
mod storage;
mod tray;
mod usage;
mod usage_window;

use tauri::{plugin::TauriPlugin, AppHandle, Emitter, Manager, Url, WindowEvent, Wry};

/// Label of the pet window, as declared in tauri.conf.json.
pub const MAIN_WINDOW: &str = "main";

/// Brings the pet back onto the desktop.
pub fn show_pet(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        // Lets the pet check it is still on a screen (monitors may have changed while hidden).
        let _ = app.emit_to(MAIN_WINDOW, events::SHOWN, ());
    }
}

/// Makes sure the pet is visible without bringing his window to the front,
/// so whatever the user is typing in is not interrupted.
pub fn show_pet_quietly(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        if !window.is_visible().unwrap_or(true) {
            let _ = window.show();
            let _ = app.emit_to(MAIN_WINDOW, events::SHOWN, ());
        }
    }
}

/// Hides the pet but keeps the app alive in the system tray.
pub fn hide_pet(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.hide();
    }
}

/// True for the pages that belong to this app; everything else is refused.
///
/// The pet only ever shows its own bundled page. It has no links and never
/// needs to open a website, so any attempt to navigate elsewhere (a file or
/// link dropped on the window, or injected script) is blocked here.
fn is_app_page(url: &Url) -> bool {
    match (url.scheme(), url.host_str()) {
        // The bundled page, as served inside the installed app.
        ("tauri", Some("localhost")) => true,
        // Exactly this origin and no other port: Tauri treats it as the app
        // itself and gives it the app's commands, so a look-alike such as
        // http://tauri.localhost:8080 (which any local program could serve)
        // must never be accepted.
        ("http", Some("tauri.localhost")) => url.port().is_none(),
        // Blank page the webview starts from.
        ("about", None) => url.path() == "blank",
        // Development only: the local Vite server.
        ("http", Some("localhost")) => cfg!(debug_assertions) && url.port() == Some(1420),
        _ => false,
    }
}

fn navigation_guard() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::<Wry>::new("navigation-guard")
        .on_navigation(|_webview, url| is_app_page(url))
        .build()
}

/// Tells the user why the pet did not start. Without this the app would
/// simply vanish, because a windowed program has no console to print to.
#[cfg(windows)]
fn report_fatal_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
    let text = wide(&format!("Baymax could not start.\n\n{message}"));
    let title = wide("Baymax Desktop Pet");
    // SAFETY: both pointers are valid, null-terminated UTF-16 strings that
    // outlive the call; a null owner window is allowed.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn report_fatal_error(message: &str) {
    eprintln!("Baymax could not start: {message}");
}

pub fn run() {
    // Opened a second time: show the Baymax that is already running instead
    // of starting another one.
    if !single_instance::claim() {
        return;
    }

    let result = tauri::Builder::default()
        .plugin(navigation_guard())
        .manage(click_through::ClickThrough::default())
        .setup(|app| {
            let handle = app.handle();

            let saved = settings::load(handle);
            let size = saved.size;
            app.manage(settings::SettingsState(std::sync::Mutex::new(saved)));
            app.manage(usage::UsageState::load(handle));
            app.manage(assistant::AssistantState::default());
            app.manage(claude_usage::ClaudeUsageState::default());
            app.manage(screen_time::ScreenTimeState::load(handle));

            let pet_menu = menu::build(handle, size)?;
            tray::create(handle, &pet_menu.menu)?;
            app.manage(pet_menu);

            // The window starts hidden (tauri.conf.json) so it can be given the
            // saved size before anyone sees it.
            if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                let side = size.window_side();
                let _ = window.set_size(tauri::LogicalSize::new(side, side));
                let _ = window.center();
                let _ = window.show();
            }

            click_through::start(handle);
            screen_time::start(handle);
            Ok(())
        })
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .on_window_event(|window, event| {
            // Alt+F4 (or any other close request) only hides the pet. The app
            // keeps running in the tray until the user picks "Exit Application".
            // Closing the chat window hides it too, so the conversation on
            // screen is still there when it is opened again.
            if let WindowEvent::Destroyed = event {
                // The usage window really closes; what it read is forgotten.
                if window.label() == usage_window::USAGE_WINDOW {
                    usage_window::closed(window.app_handle());
                }
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == MAIN_WINDOW {
                    api.prevent_close();
                    let _ = window.hide();
                } else if window.label() == chat_window::CHAT_WINDOW {
                    api.prevent_close();
                    chat_window::hide(window.app_handle());
                }
            }
        })
        // Everything a page may ask the desktop shell to do, besides the window
        // permissions in the capability files. Each command must also be listed
        // in build.rs and granted by name:
        // - the pet's page (capabilities/default.json): say where Baymax is in
        //   the window, ask for his menu to be shown, put the bubble away;
        // - the chat page (capabilities/chat.json): the assistant commands;
        // - the usage page (capabilities/usage.json): read the usage numbers,
        //   turn screen time on or off, delete it;
        // - the hover bubble (capabilities/glance.json): read its numbers.
        .invoke_handler(tauri::generate_handler![
            click_through::set_hit_regions,
            menu::show_pet_menu,
            glance_window::dismiss_glance,
            assistant::assistant_status,
            assistant::assistant_set_key,
            assistant::assistant_clear_key,
            assistant::assistant_set_model,
            assistant::assistant_send,
            assistant::assistant_cancel,
            assistant::assistant_new_chat,
            assistant::assistant_reset_usage,
            usage_window::ai_usage,
            screen_time::screen_time_set_enabled,
            screen_time::screen_time_clear,
            glance_window::glance_data
        ])
        .run(tauri::generate_context!());

    if let Err(error) = result {
        report_fatal_error(&error.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(url: &str) -> bool {
        is_app_page(&Url::parse(url).expect("test url must parse"))
    }

    #[test]
    fn allows_the_bundled_page() {
        assert!(allowed("http://tauri.localhost/"));
        assert!(allowed("http://tauri.localhost/index.html"));
        assert!(allowed("http://tauri.localhost/chat.html"));
        assert!(allowed("http://tauri.localhost/usage.html"));
        assert!(allowed("http://tauri.localhost/glance.html"));
        assert!(allowed("tauri://localhost/"));
        assert!(allowed("about:blank"));
    }

    #[test]
    fn refuses_everything_else() {
        assert!(!allowed("https://example.com/"));
        assert!(!allowed("http://evil.tauri.localhost.example.com/"));
        assert!(!allowed("http://tauri.localhost.example.com/"));
        // Same name on another port or scheme is not the app: any local
        // program could be serving it.
        assert!(!allowed("http://tauri.localhost:8080/"));
        assert!(!allowed("https://tauri.localhost/"));
        assert!(!allowed("https://tauri.localhost:8443/chat.html"));
        assert!(!allowed("file:///C:/Users/someone/page.html"));
        assert!(!allowed("data:text/html,<script>alert(1)</script>"));
        assert!(!allowed("javascript:alert(1)"));
        assert!(!allowed("about:srcdoc"));
        assert!(!allowed("http://localhost:8080/"));
        assert!(!allowed("http://127.0.0.1:1420/"));
    }

    #[test]
    fn dev_server_only_in_debug_builds() {
        assert_eq!(allowed("http://localhost:1420/"), cfg!(debug_assertions));
    }
}
