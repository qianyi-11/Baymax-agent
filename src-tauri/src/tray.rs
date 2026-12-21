use tauri::{
    menu::Menu,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Wry,
};

use crate::show_pet;

/// Creates the system tray icon. It shows the same menu as right-clicking
/// Baymax (see menu.rs); menu clicks are handled there.
pub fn create(app: &AppHandle, menu: &Menu<Wry>) -> tauri::Result<()> {
    let mut builder = TrayIconBuilder::with_id("baymax-tray")
        .tooltip("Baymax")
        .menu(menu)
        // Left click shows the pet; the menu is on right click.
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_pet(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
