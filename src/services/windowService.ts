import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  availableMonitors,
  getCurrentWindow,
  PhysicalPosition,
  type Monitor,
} from "@tauri-apps/api/window";

/**
 * Thin wrapper around the Tauri window API.
 *
 * Every function is a no-op when the page is opened in a normal browser
 * (for example `npm run dev` without Tauri), so the UI can still be previewed.
 */

interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** True when running inside the Tauri desktop shell. */
export function isDesktop(): boolean {
  return isTauri();
}

/** Hands the current mouse press over to Windows so it moves the pet window. */
export async function startWindowDrag(): Promise<void> {
  if (!isDesktop()) return;
  try {
    await getCurrentWindow().startDragging();
  } catch (error) {
    console.error("[window] could not start dragging", error);
  }
}

/** Calls `handler` each time the window position changes. Returns a cleanup function. */
export function onWindowMoved(handler: () => void): () => void {
  if (!isDesktop()) return () => {};

  let unlisten: (() => void) | undefined;
  let cancelled = false;

  getCurrentWindow()
    .onMoved(handler)
    .then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    })
    .catch((error) => {
      console.error("[window] could not watch window movement", error);
    });

  return () => {
    cancelled = true;
    unlisten?.();
  };
}

function monitorRect(monitor: Monitor): Rect {
  // workArea excludes the taskbar; older runtimes only expose the full monitor.
  const area = monitor.workArea ?? { position: monitor.position, size: monitor.size };
  return {
    x: area.position.x,
    y: area.position.y,
    width: area.size.width,
    height: area.size.height,
  };
}

function contains(rect: Rect, x: number, y: number): boolean {
  return x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height;
}

/** Squared distance from a point to the nearest edge of a rectangle (0 if inside). */
function distanceSquared(rect: Rect, x: number, y: number): number {
  const dx = Math.max(rect.x - x, 0, x - (rect.x + rect.width));
  const dy = Math.max(rect.y - y, 0, y - (rect.y + rect.height));
  return dx * dx + dy * dy;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

/**
 * Works out where the window should sit so the pet can always be reached.
 *
 * The pet may hang partly off a screen edge, but its centre must stay on a
 * monitor. If the centre is off every monitor (dragged too far, or a monitor
 * was unplugged), the window is pulled fully onto the nearest one.
 *
 * Returns null when the window is already fine. Exported for testing.
 */
export function resolveOnScreenPosition(
  windowRect: Rect,
  monitors: Rect[],
): { x: number; y: number } | null {
  if (monitors.length === 0) return null;

  const centreX = windowRect.x + windowRect.width / 2;
  const centreY = windowRect.y + windowRect.height / 2;

  if (monitors.some((monitor) => contains(monitor, centreX, centreY))) return null;

  let nearest = monitors[0];
  let nearestDistance = Number.POSITIVE_INFINITY;
  for (const monitor of monitors) {
    const distance = distanceSquared(monitor, centreX, centreY);
    if (distance < nearestDistance) {
      nearest = monitor;
      nearestDistance = distance;
    }
  }

  return {
    x: Math.round(fitAlongAxis(windowRect.x, windowRect.width, nearest.x, nearest.width)),
    y: Math.round(fitAlongAxis(windowRect.y, windowRect.height, nearest.y, nearest.height)),
  };
}

/**
 * Places a span of `size` inside `[areaStart, areaStart + areaSize]`, moving it
 * as little as possible. A span that is too big to fit is centred instead, so
 * the pet (which stands in the middle of its window) still lands on screen.
 */
function fitAlongAxis(start: number, size: number, areaStart: number, areaSize: number): number {
  if (size > areaSize) return areaStart + (areaSize - size) / 2;
  return clamp(start, areaStart, areaStart + areaSize - size);
}

/** Moves the pet back onto a monitor if it has ended up out of reach. */
export async function keepWindowOnScreen(): Promise<void> {
  if (!isDesktop()) return;
  try {
    const appWindow = getCurrentWindow();
    const [position, size, monitors] = await Promise.all([
      appWindow.outerPosition(),
      appWindow.outerSize(),
      availableMonitors(),
    ]);

    const target = resolveOnScreenPosition(
      { x: position.x, y: position.y, width: size.width, height: size.height },
      monitors.map(monitorRect),
    );

    if (target) {
      await appWindow.setPosition(new PhysicalPosition(target.x, target.y));
    }
  } catch (error) {
    console.error("[window] could not check screen bounds", error);
  }
}

/**
 * Tells the desktop shell which rectangles of the window should receive the
 * mouse. Everywhere else, clicks pass through to whatever is underneath.
 *
 * Rectangles are in CSS pixels relative to the window; they are converted to
 * physical pixels here. Until something is reported, the whole window lets
 * the mouse through (see src-tauri/src/click_through.rs).
 */
export async function setHitRegions(regions: Rect[]): Promise<void> {
  if (!isDesktop()) return;
  const scale = window.devicePixelRatio || 1;
  try {
    await invoke("set_hit_regions", {
      regions: regions.map((region) => ({
        x: region.x * scale,
        y: region.y * scale,
        width: region.width * scale,
        height: region.height * scale,
      })),
    });
  } catch (error) {
    console.error("[window] could not update clickable regions", error);
  }
}

/**
 * Opens the pet's menu at the mouse cursor. The menu itself is native and
 * lives in the desktop shell (src-tauri/src/menu.rs); the page only asks for
 * it to appear.
 */
export async function showPetMenu(): Promise<void> {
  if (!isDesktop()) return;
  try {
    await invoke("show_pet_menu");
  } catch (error) {
    console.error("[window] could not open the menu", error);
  }
}

/**
 * Puts the hover bubble away (and keeps it away until the cursor has left
 * Baymax), because he is being clicked, dragged or his menu is opening.
 */
export async function dismissGlance(): Promise<void> {
  if (!isDesktop()) return;
  try {
    await invoke("dismiss_glance");
  } catch (error) {
    console.error("[window] could not put the bubble away", error);
  }
}
