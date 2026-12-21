/**
 * Describes the Baymax GLB as it was inspected on 2026-12-20
 * (source: assets-source/hi3d-baymax_armoured_2.glb, exported from Blender 4.5).
 *
 * Verified facts about the file:
 * - 25 separate meshes under one root node called "Baymax".
 * - No skeleton. The white body (torso, arms and legs) is ONE connected mesh,
 *   so limbs cannot be posed individually without a rig.
 * - Two baked clips, "Assemble" and "Disassemble" (5.9 s each), which move the
 *   22 armour nodes only. The body, head and face are never animated.
 * - Feet rest on y = 0, the model is ~1 unit tall and faces +Z.
 *
 * Everything that depends on node names lives here, so a re-exported model
 * only needs this file updated.
 */

/** Served from /public. The textures were reduced from 8192px to 2048px. */
export const BAYMAX_MODEL_URL = "/models/baymax/baymax.glb";

export const BODY_NODE = "Inflatable_Body";
export const HEAD_NODE = "Inflatable_Head";
export const FACE_NODE = "Face_Eyes_and_Line";

/** The 22 armour pieces, in the order the baked "Assemble" clip attaches them. */
export const ARMOUR_NODES = [
  "Chest_Armor",
  "Back_Armor",
  "Upper_Chest_Plate",
  "Abdomen_Armor",
  "Left_Shoulder",
  "Right_Shoulder",
  "Left_Upper_Arm",
  "Right_Upper_Arm",
  "Left_Forearm",
  "Right_Forearm",
  "Left_Gauntlet",
  "Right_Gauntlet",
  "Left_Thigh",
  "Right_Thigh",
  "Left_Knee",
  "Right_Knee",
  "Left_Lower_Leg",
  "Right_Lower_Leg",
  "Left_Foot",
  "Right_Foot",
  "Helmet",
  "Visor_Frame",
] as const;

export type ArmourNodeName = (typeof ARMOUR_NODES)[number];

export const ANIMATION_CLIPS = {
  assemble: "Assemble",
  disassemble: "Disassemble",
} as const;

/**
 * The parts of the body that are swapped one at a time during the
 * transformation: the round part is replaced by the slim, armoured part at
 * the moment that region's armour lands. "Left" is the character's own left (+X).
 */
export const BODY_REGIONS = ["torso", "armLeft", "armRight", "legLeft", "legRight", "head"] as const;

export type BodyRegion = (typeof BODY_REGIONS)[number];

/**
 * For each region, the armour piece whose arrival (or departure) marks the swap.
 * The chest is deliberately the torso's marker in both directions: it lands
 * first when assembling and leaves last when disassembling.
 */
export const REGION_TRIGGER: Record<BodyRegion, ArmourNodeName> = {
  torso: "Chest_Armor",
  armLeft: "Left_Upper_Arm",
  armRight: "Right_Upper_Arm",
  legLeft: "Left_Thigh",
  legRight: "Right_Thigh",
  head: "Helmet",
};

/**
 * Where the slim body (one fused mesh) is cut into torso, arms and legs.
 * Heights and half-widths in model units, measured from cross-sections of the
 * mesh: the torso is at most 0.14 wide above the hips (0.18 at the hips), the
 * arms start beyond that, and the legs separate below y = 0.33. Every cut
 * ends up hidden underneath an armour piece.
 */
export const SLIM_BODY_CUTS = {
  /** Below this height the torso has ended and the two legs begin. */
  legTop: 0.33,
  /** Anything further out than this (above the hips) belongs to an arm. */
  armInnerUpper: 0.145,
  /** At hip height the torso is wider, so the arm boundary moves out. */
  armInnerLower: 0.22,
  hipHeight: 0.44,
} as const;

/**
 * The armour plates that move with each arm when it is raised (for the wave).
 * The shoulder cap stays on the torso. The slim arm inside moves with them.
 */
export const ARM_PIECES: Record<"left" | "right", readonly ArmourNodeName[]> = {
  left: ["Left_Shoulder", "Left_Upper_Arm", "Left_Forearm", "Left_Gauntlet"],
  right: ["Right_Shoulder", "Right_Upper_Arm", "Right_Forearm", "Right_Gauntlet"],
};

/**
 * The point the left arm swings around, in model units: just inside the top
 * of the slim arm, under the shoulder cap. The right shoulder is its mirror
 * image (x negated).
 */
export const LEFT_SHOULDER_PIVOT: readonly [number, number, number] = [0.2, 0.78, 0];
