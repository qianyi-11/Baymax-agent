fn main() {
    // Listing the app's own commands here makes Tauri refuse them unless a
    // capability file grants them by name (capabilities/default.json), the
    // same as its built-in commands. Without this list, any page shown in the
    // window could call them.
    let attributes = tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            // The pet's page.
            "set_hit_regions",
            "show_pet_menu",
            "dismiss_glance",
            // The chat page.
            "assistant_status",
            "assistant_set_key",
            "assistant_clear_key",
            "assistant_set_model",
            "assistant_send",
            "assistant_cancel",
            "assistant_new_chat",
            "assistant_reset_usage",
            // The usage page.
            "ai_usage",
            "screen_time_set_enabled",
            "screen_time_clear",
            // The hover bubble.
            "glance_data",
        ]),
    );
    tauri_build::try_build(attributes).expect("failed to run the Tauri build script");
}
