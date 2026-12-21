/**
 * Camera and on-screen layout of the character.
 *
 * The window is deliberately much larger than Baymax: armour pieces need room
 * to fly in from the sides, top and bottom. The camera never moves or zooms;
 * it always shows the same slice of the scene, so:
 *
 * - Baymax stands at the exact centre of the window.
 * - His on-screen size depends only on the window's height
 *   (window height / VIEW.height = pixels per model unit).
 * - Changing the pet's size later means resizing the window, never scaling
 *   the model, so proportions are always preserved.
 */

/** The slice of the scene the camera shows, in model units (Baymax is ~1 tall). */
export const VIEW = {
  /** Visible height at Baymax's distance. 2.5 leaves ~0.75 of free space above and below him. */
  height: 2.5,
  /** The point at the centre of the view: the middle of Baymax's body. */
  centreY: 0.5,
  /** Distance from the camera to that point. */
  distance: 2.6,
  /** Degrees the camera sits above eye level, looking slightly down. */
  elevation: 7,
  near: 0.1,
  far: 30,
} as const;

/** Vertical field of view, in degrees, that makes VIEW.height fill the window. */
export const CAMERA_FOV = (2 * Math.atan(VIEW.height / 2 / VIEW.distance) * 180) / Math.PI;

const elevation = (VIEW.elevation * Math.PI) / 180;

export const CAMERA_POSITION: [number, number, number] = [
  0,
  VIEW.centreY + VIEW.distance * Math.sin(elevation),
  VIEW.distance * Math.cos(elevation),
];

export const CAMERA_TARGET: [number, number, number] = [0, VIEW.centreY, 0];

/** Size of the area Baymax himself occupies (armoured silhouette), in model units. */
export const CHARACTER_BOX = {
  width: 0.92,
  height: 1.06,
} as const;

export interface PixelRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * The rectangle Baymax covers inside a window of the given size (same units
 * as the inputs). Used to tell the desktop shell which part of the window
 * should react to the mouse.
 */
export function characterRect(windowWidth: number, windowHeight: number): PixelRect {
  const pixelsPerUnit = windowHeight / VIEW.height;
  const width = CHARACTER_BOX.width * pixelsPerUnit;
  const height = CHARACTER_BOX.height * pixelsPerUnit;
  return {
    x: (windowWidth - width) / 2,
    y: (windowHeight - height) / 2,
    width,
    height,
  };
}
