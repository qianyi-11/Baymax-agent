//! The pet's menu: everything Baymax can be asked to do.
//!
//! One native menu is shared by two places, so they can never disagree:
//! right-clicking Baymax, and right-clicking his icon in the system tray.
//!
//! The menu is built and handled entirely here in the native shell. The pet's
//! page can only ask for it to be shown; it cannot add items or decide what
//! they do.

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow, Wry,
};

use crate::settings::{self, PetSize, SettingsState};
use crate::screen_time::ScreenTimeState;
use crate::{chat_window, events, hide_pet, show_pet, show_pet_quietly, usage_window, MAIN_WINDOW};

// Menu item ids.
const ID_CHAT: &str = "chat";
const ID_USAGE: &str = "usage";
const ID_SHOW: &str = "show";
const ID_HIDE: &str = "hide";
const ID_ARMOUR: &str = "toggle-armour";
const ID_WAVE: &str = "wave";
const ID_SLEEP: &str = "toggle-sleep";
const ID_EXIT: &str = "exit";

/// The shared menu, plus the size entries whose tick marks change.
pub struct PetMenu {
    pub menu: Menu<Wry>,
    size_items: Vec<(PetSize, CheckMenuItem<Wry>)>,
}

impl PetMenu {
    fn mark_size(&self, current: PetSize) {
        for (size, item) in &self.size_items {
            let _ = item.set_checked(*size == current);
        }
    }
}

/// Builds the menu. `current` is the size to tick.
pub fn build(app: &AppHandle, current: PetSize) -> tauri::Result<PetMenu> {
    let chat = MenuItem::with_id(app, ID_CHAT, "Chat with Baymax…", true, None::<&str>)?;
    let usage = MenuItem::with_id(app, ID_USAGE, "Screen time & AI usage…", true, None::<&str>)?;
    let show = MenuItem::with_id(app, ID_SHOW, "Show Baymax", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, ID_HIDE, "Hide Baymax", true, None::<&str>)?;
    let armour = MenuItem::with_id(app, ID_ARMOUR, "Armour on / off", true, None::<&str>)?;
    let wave = MenuItem::with_id(app, ID_WAVE, "Wave", true, None::<&str>)?;
    let sleep = MenuItem::with_id(app, ID_SLEEP, "Sleep / Wake up", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, ID_EXIT, "Exit Application", true, None::<&str>)?;

    let mut size_items = Vec::with_capacity(PetSize::ALL.len());
    for size in PetSize::ALL {
        let item = CheckMenuItem::with_id(
            app,
            size.menu_id(),
            size.label(),
            true,
            size == current,
            None::<&str>,
        )?;
        size_items.push((size, item));
    }
    let size_menu = Submenu::with_items(
        app,
        "Size",
        true,
        &[&size_items[0].1, &size_items[1].1, &size_items[2].1],
    )?;

    let menu = Menu::with_items(
        app,
        &[
            &chat,
            &usage,
            &PredefinedMenuItem::separator(app)?,
            &armour,
            &wave,
            &sleep,
            &PredefinedMenuItem::separator(app)?,
            &size_menu,
            &PredefinedMenuItem::separator(app)?,
            &show,
            &hide,
            &PredefinedMenuItem::separator(app)?,
            &exit,
        ],
    )?;

    Ok(PetMenu { menu, size_items })
}

/// Sends a command to the pet window, making sure it is visible first so the
/// user can see the result.
fn send_to_pet(app: &AppHandle, event: &str) {
    show_pet(app);
    let _ = app.emit_to(MAIN_WINDOW, event, ());
}

/// Called for every click on a menu item, from either place the menu appears.
pub fn handle_event(app: &AppHandle, id: &str) {
    match id {
        ID_CHAT => {
            // A window cannot be created from inside this handler (it runs on
            // the main thread; see chat_window::open), so it is done beside it.
            let app = app.clone();
            std::thread::spawn(move || chat_window::open(&app));
        }
        ID_USAGE => {
            let app = app.clone();
            std::thread::spawn(move || usage_window::open(&app));
        }
        ID_SHOW => show_pet(app),
        ID_HIDE => hide_pet(app),
        ID_ARMOUR => send_to_pet(app, events::TOGGLE_ARMOUR),
        ID_WAVE => send_to_pet(app, events::WAVE),
        ID_SLEEP => send_to_pet(app, events::TOGGLE_SLEEP),
        ID_EXIT => {
            // Keep the last few seconds of screen time.
            app.state::<ScreenTimeState>().save_now(app);
            app.exit(0)
        }
        other => {
            if let Some(size) = PetSize::from_menu_id(other) {
                choose_size(app, size, true);
            }
        }
    }
}

/// Changes the pet's size: resizes his window, ticks the menu entry and
/// remembers the choice. `focus` brings his window to the front as well; the
/// assistant passes false so typing in the chat window is not interrupted.
pub fn choose_size(app: &AppHandle, size: PetSize, focus: bool) {
    {
        let state = app.state::<SettingsState>();
        let Ok(mut current) = state.0.lock() else {
            return;
        };
        current.size = size;
        // Saved while the lock is held, so two changes at the same moment
        // (a menu click and the assistant) cannot write over each other.
        settings::save(app, &current);
    }

    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        resize_keeping_centre(&window, size);
    }
    app.state::<PetMenu>().mark_size(size);
    if focus {
        show_pet(app);
    } else {
        show_pet_quietly(app);
    }
}

/// Sets the window to the size for `size` without moving Baymax: he stands at
/// the centre of his window, so the centre is what must stay put.
pub fn resize_keeping_centre(window: &WebviewWindow, size: PetSize) {
    let side = size.window_side();
    let before = window.outer_position().ok().zip(window.outer_size().ok());

    if window.set_size(LogicalSize::new(side, side)).is_err() {
        return;
    }

    let Some((position, old_size)) = before else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let new_side = (side * scale).round() as i32;
    let x = position.x + (old_size.width as i32 - new_side) / 2;
    let y = position.y + (old_size.height as i32 - new_side) / 2;
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// Shows the menu at the mouse cursor. Called by the pet's page on right-click.
#[tauri::command]
pub fn show_pet_menu(window: WebviewWindow, menu: State<'_, PetMenu>) {
    // A Windows menu only closes when you click elsewhere or press Escape if
    // its window is the one in use, so make sure it is before showing it.
    let _ = window.set_focus();
    let _ = window.popup_menu(&menu.menu);
}
