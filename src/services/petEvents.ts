import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isDesktop } from "./windowService";

/**
 * Events sent from the Rust side (the pet's menu and the assistant) to the
 * pet window. The names must match src-tauri/src/events.rs.
 */
export const PetEvent = {
  ToggleArmour: "pet://toggle-armour",
  Wave: "pet://wave",
  ToggleSleep: "pet://toggle-sleep",
  /** From the assistant. Carries `true` (armour on) or `false` (armour off). */
  SetArmour: "pet://set-armour",
  /** From the assistant. Carries `true` (go to sleep) or `false` (wake up). */
  SetSleeping: "pet://set-sleeping",
  /** Baymax has just answered in the chat window. */
  Replied: "pet://replied",
  /** The pet window was just shown again (it may have been hidden for a long time). */
  Shown: "pet://shown",
} as const;

export type PetEventName = (typeof PetEvent)[keyof typeof PetEvent];

/**
 * Subscribe to an event from the native shell. The handler receives whatever
 * the event carries (nothing, for most). Returns a cleanup function that is
 * safe to call at any time.
 */
export function onPetEvent(name: PetEventName, handler: (payload: unknown) => void): () => void {
  if (!isDesktop()) return () => {};

  let unlisten: UnlistenFn | undefined;
  let cancelled = false;

  listen(name, (event) => handler(event.payload))
    .then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    })
    .catch((error) => {
      console.error(`[pet] could not listen for ${name}`, error);
    });

  return () => {
    cancelled = true;
    unlisten?.();
  };
}
