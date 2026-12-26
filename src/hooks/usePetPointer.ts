import { useCallback, useEffect, useRef } from "react";
import { onPetEvent, PetEvent } from "../services/petEvents";
import { keepWindowOnScreen, onWindowMoved, startWindowDrag } from "../services/windowService";

/** How far (in CSS pixels) the mouse must travel before a press counts as a drag. */
const DRAG_THRESHOLD_PX = 5;

/** How long the window must sit still before we treat a drag as finished. */
const MOVE_SETTLE_MS = 180;

/** Two clicks this close in time and place count as a double-click. */
const DOUBLE_CLICK_MS = 400;
const DOUBLE_CLICK_DISTANCE_PX = 12;

/** The parts of a pointer event this hook needs (DOM and React events both fit). */
export interface PointerLike {
  button: number;
  buttons: number;
  screenX: number;
  screenY: number;
}

interface PressState {
  startX: number;
  startY: number;
  dragging: boolean;
}

interface ClickRecord {
  time: number;
  x: number;
  y: number;
}

interface PetPointerHandlers {
  /** A single click on the pet. Fires straight away, also for the first click of a double-click. */
  onClick: () => void;
  /** The second click of a double-click. `onClick` is not fired for it. */
  onDoubleClick: () => void;
  /** The pet has started to be dragged (so the press was not a click after all). */
  onDragStart?: () => void;
}

interface PetPointer {
  /** Call when the primary button goes down ON the character. */
  onPointerDown: (event: PointerLike) => void;
}

/**
 * Tells clicks, double-clicks and drags of the pet apart.
 *
 * - Press and release without moving      -> `onClick`.
 * - The same again, quickly, same place   -> `onDoubleClick`.
 * - Press and move past the threshold     -> the window is dragged; no click.
 *
 * A single click reacts immediately rather than waiting to see whether a
 * second one follows, so the pet never feels sluggish. That means a
 * double-click is always "click, then double-click"; the single-click action
 * must therefore be something harmless that can be followed by the other
 * (a hop).
 *
 * Only the press has to land on the character; movement and release are
 * watched on the whole window so a fast drag is never missed.
 *
 * Once a drag starts, Windows takes over the mouse and the webview does not
 * receive the release. We therefore detect "drag finished" by waiting for the
 * window to stop moving, then check it is still reachable on a screen.
 */
export function usePetPointer(handlers: PetPointerHandlers): PetPointer {
  const press = useRef<PressState | null>(null);
  const lastClick = useRef<ClickRecord | null>(null);
  const handlersRef = useRef(handlers);
  handlersRef.current = handlers;

  useEffect(() => {
    let settleTimer: number | undefined;

    const stopWatching = onWindowMoved(() => {
      // The pet moved, so an earlier click no longer pairs with the next one.
      lastClick.current = null;
      window.clearTimeout(settleTimer);
      settleTimer = window.setTimeout(() => {
        press.current = null;
        void keepWindowOnScreen();
      }, MOVE_SETTLE_MS);
    });

    // Also correct a bad starting position (e.g. a monitor that is no longer attached),
    // and check again whenever the pet is brought back from the tray: screens
    // may have been unplugged or rescaled while it was hidden.
    void keepWindowOnScreen();
    const stopWatchingShown = onPetEvent(PetEvent.Shown, () => void keepWindowOnScreen());

    const handleMove = (event: PointerEvent) => {
      const state = press.current;
      if (!state || state.dragging) return;

      // The button was released outside the window; forget the stale press.
      if ((event.buttons & 1) === 0) {
        press.current = null;
        return;
      }

      const distance = Math.hypot(event.screenX - state.startX, event.screenY - state.startY);
      if (distance >= DRAG_THRESHOLD_PX) {
        state.dragging = true;
        lastClick.current = null;
        handlersRef.current.onDragStart?.();
        void startWindowDrag();
      }
    };

    const handleUp = (event: PointerEvent) => {
      if (event.button !== 0) return;
      const state = press.current;
      press.current = null;
      if (!state || state.dragging) return;

      const now = performance.now();
      const previous = lastClick.current;
      const isSecondClick =
        previous !== null &&
        now - previous.time <= DOUBLE_CLICK_MS &&
        Math.hypot(event.screenX - previous.x, event.screenY - previous.y) <= DOUBLE_CLICK_DISTANCE_PX;

      if (isSecondClick) {
        // A third quick click starts a new pair instead of a second double-click.
        lastClick.current = null;
        handlersRef.current.onDoubleClick();
      } else {
        lastClick.current = { time: now, x: event.screenX, y: event.screenY };
        handlersRef.current.onClick();
      }
    };

    const handleCancel = () => {
      press.current = null;
    };

    window.addEventListener("pointermove", handleMove);
    window.addEventListener("pointerup", handleUp);
    window.addEventListener("pointercancel", handleCancel);

    return () => {
      window.clearTimeout(settleTimer);
      stopWatching();
      stopWatchingShown();
      window.removeEventListener("pointermove", handleMove);
      window.removeEventListener("pointerup", handleUp);
      window.removeEventListener("pointercancel", handleCancel);
    };
  }, []);

  const onPointerDown = useCallback((event: PointerLike) => {
    if (event.button !== 0) return;
    press.current = { startX: event.screenX, startY: event.screenY, dragging: false };
  }, []);

  return { onPointerDown };
}
