import { ModelStructureError } from "../characterRig";

/** Turns a loading or rendering failure into a short message a user can act on. */
export function describeModelError(error: unknown): string {
  if (error instanceof ModelStructureError) return error.message;

  const text = error instanceof Error ? error.message : String(error);

  if (/webgl|context/i.test(text)) {
    return "3D graphics are unavailable";
  }
  if (/fetch|load|404|network|unexpected token|json|glb|gltf/i.test(text)) {
    return "Model file missing or damaged";
  }
  return "Baymax could not be displayed";
}
