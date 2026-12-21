// Stops an extra console window from opening behind the pet in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    baymax_desktop_pet_lib::run()
}
