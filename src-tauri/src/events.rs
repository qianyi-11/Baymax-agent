//! Names of the events the native shell sends to the pet window.
//! They must match src/services/petEvents.ts.

/// The pet window was just shown again.
pub const SHOWN: &str = "pet://shown";
pub const TOGGLE_ARMOUR: &str = "pet://toggle-armour";
pub const WAVE: &str = "pet://wave";
pub const TOGGLE_SLEEP: &str = "pet://toggle-sleep";
/// Carries `true` (armour on) or `false` (armour off).
pub const SET_ARMOUR: &str = "pet://set-armour";
/// Carries `true` (go to sleep) or `false` (wake up).
pub const SET_SLEEPING: &str = "pet://set-sleeping";
/// Baymax has just answered in the chat window.
pub const REPLIED: &str = "pet://replied";
