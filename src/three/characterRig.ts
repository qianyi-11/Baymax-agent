import { Box3, BufferGeometry, Mesh, type Object3D, type Quaternion, Vector3 } from "three";
import {
  ARM_PIECES,
  ARMOUR_NODES,
  LEFT_SHOULDER_PIVOT,
  BODY_NODE,
  FACE_NODE,
  HEAD_NODE,
  SLIM_BODY_CUTS,
  type ArmourNodeName,
  type BodyRegion,
} from "./modelManifest";

/**
 * Handles to the parts of the armoured GLB that the app shows, hides and animates.
 *
 * The model has no skeleton, so this is what stands in for one: named nodes,
 * the slim body cut into regions, and a few measurements from the real geometry.
 */
export interface CharacterRig {
  root: Object3D;
  /**
   * The slim white body, by region. Torso, arms and legs are pieces cut from
   * the single body mesh; the head region is the head mesh plus the face.
   */
  regions: Record<BodyRegion, Object3D[]>;
  /** Null when the face mesh is missing; blinking is then skipped. */
  face: { node: Object3D; position: Vector3; scale: Vector3 } | null;
  armour: Map<ArmourNodeName, Object3D>;
  /**
   * Each arm as a unit that can swing at the shoulder: its armour plates plus
   * the slim arm inside. Null if the plates are missing or arranged in a way
   * the swing cannot handle; the wave is then skipped for the armoured form.
   */
  arms: { left: ArmGroup | null; right: ArmGroup | null };
  /** Height of the eyes above the face node's origin (blink pivot). */
  eyeHeight: number;
  /** Armour pieces named in the manifest but not found in the file. */
  missingArmour: ArmourNodeName[];
}

/** Pieces that rotate together around one point, with the pose the file gave them. */
export interface ArmGroup {
  /** The shoulder, in the coordinate space the pieces share. */
  pivot: Vector3;
  parts: { node: Object3D; position: Vector3; quaternion: Quaternion }[];
}

export class ModelStructureError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ModelStructureError";
  }
}

const RIG_KEY = "baymaxCharacterRig";

/** Bounding box of a node's own geometry, in the node's local space. */
function localBounds(node: Object3D): Box3 {
  const box = new Box3();
  node.traverse((child) => {
    if (child instanceof Mesh) {
      child.geometry.computeBoundingBox();
      if (child.geometry.boundingBox) box.union(child.geometry.boundingBox);
    }
  });
  return box;
}

const noRaycast = () => {};

/** Shows or hides a node. Hidden nodes also stop catching mouse clicks. */
export function setNodeInteractive(node: Object3D, visible: boolean): void {
  node.visible = visible;
  node.traverse((child) => {
    if (child instanceof Mesh) {
      child.raycast = visible ? Mesh.prototype.raycast : noRaycast;
    }
  });
}

export function setArmourVisible(rig: CharacterRig, visible: boolean): void {
  for (const node of rig.armour.values()) setNodeInteractive(node, visible);
}

export function setSlimRegionVisible(rig: CharacterRig, region: BodyRegion, visible: boolean): void {
  for (const node of rig.regions[region]) setNodeInteractive(node, visible);
}

/** Puts the nodes the animator moves back exactly where the file had them. */
export function resetToRestPose(rig: CharacterRig): void {
  if (rig.face) {
    rig.face.node.position.copy(rig.face.position);
    rig.face.node.scale.copy(rig.face.scale);
  }
  rig.root.position.set(0, 0, 0);
  rig.root.rotation.set(0, 0, 0);
  rig.root.scale.set(1, 1, 1);
}

type LimbRegion = Exclude<BodyRegion, "head">;

function classify(x: number, y: number): LimbRegion {
  const armBoundary = y < SLIM_BODY_CUTS.hipHeight ? SLIM_BODY_CUTS.armInnerLower : SLIM_BODY_CUTS.armInnerUpper;
  if (Math.abs(x) > armBoundary) return x > 0 ? "armLeft" : "armRight";
  if (y < SLIM_BODY_CUTS.legTop) return x > 0 ? "legLeft" : "legRight";
  return "torso";
}

/**
 * Cuts the fused body mesh into torso, arms and legs so each can be shown on
 * its own. The pieces share the original vertex data (no copy); only the
 * triangle lists differ. The original mesh is removed from the scene.
 */
function splitSlimBody(body: Mesh): Record<LimbRegion, Mesh> {
  const source = body.geometry;
  const position = source.attributes.position;
  const index = source.index;
  if (!index || !body.parent) {
    throw new ModelStructureError("Body mesh cannot be divided into regions");
  }

  const triangles: Record<LimbRegion, number[]> = {
    torso: [],
    armLeft: [],
    armRight: [],
    legLeft: [],
    legRight: [],
  };

  // The body node is only translated, so local -> model space is one offset.
  const offsetX = body.position.x;
  const offsetY = body.position.y;
  for (let i = 0; i < index.count; i += 3) {
    const a = index.getX(i);
    const b = index.getX(i + 1);
    const c = index.getX(i + 2);
    const x = (position.getX(a) + position.getX(b) + position.getX(c)) / 3 + offsetX;
    const y = (position.getY(a) + position.getY(b) + position.getY(c)) / 3 + offsetY;
    triangles[classify(x, y)].push(a, b, c);
  }

  const parent = body.parent;
  const result = {} as Record<LimbRegion, Mesh>;
  for (const region of Object.keys(triangles) as LimbRegion[]) {
    const geometry = new BufferGeometry();
    for (const name of Object.keys(source.attributes)) {
      geometry.setAttribute(name, source.attributes[name]);
    }
    geometry.setIndex(triangles[region]);
    geometry.computeBoundingBox();
    geometry.computeBoundingSphere();

    const mesh = new Mesh(geometry, body.material);
    mesh.name = `${body.name}__${region}`;
    mesh.position.copy(body.position);
    mesh.quaternion.copy(body.quaternion);
    mesh.scale.copy(body.scale);
    parent.add(mesh);
    result[region] = mesh;
  }

  body.removeFromParent();
  return result;
}

/**
 * Groups an arm's armour plates with the slim arm inside them. All pieces
 * must hang from the same parent, because they are rotated in that shared
 * space; if they do not, or a plate is missing, there is no group.
 */
function buildArmGroup(
  side: "left" | "right",
  armour: Map<ArmourNodeName, Object3D>,
  slimArm: Object3D,
): ArmGroup | null {
  const nodes: Object3D[] = [slimArm];
  for (const name of ARM_PIECES[side]) {
    const node = armour.get(name);
    if (!node || node.parent !== slimArm.parent) return null;
    nodes.push(node);
  }

  const [x, y, z] = LEFT_SHOULDER_PIVOT;
  return {
    pivot: new Vector3(side === "left" ? x : -x, y, z),
    parts: nodes.map((node) => ({
      node,
      position: node.position.clone(),
      quaternion: node.quaternion.clone(),
    })),
  };
}

/**
 * Finds the nodes the app needs inside a loaded model and prepares them.
 *
 * Throws if the body or head is missing (the armoured form cannot be shown).
 * A missing face or armour piece is tolerated and reported instead.
 *
 * Safe to call more than once for the same model: the result is cached on it.
 */
export function buildCharacterRig(root: Object3D): CharacterRig {
  const cached = root.userData[RIG_KEY] as CharacterRig | undefined;
  if (cached) return cached;

  const bodyNode = root.getObjectByName(BODY_NODE);
  const headNode = root.getObjectByName(HEAD_NODE);
  if (!(bodyNode instanceof Mesh) || !headNode) {
    const missing = [!(bodyNode instanceof Mesh) && BODY_NODE, !headNode && HEAD_NODE].filter(Boolean).join(", ");
    throw new ModelStructureError(`Model is missing required part(s): ${missing}`);
  }

  const faceNode = root.getObjectByName(FACE_NODE) ?? null;

  const armour = new Map<ArmourNodeName, Object3D>();
  const missingArmour: ArmourNodeName[] = [];
  for (const name of ARMOUR_NODES) {
    const node = root.getObjectByName(name);
    if (node) armour.set(name, node);
    else missingArmour.push(name);
  }

  const faceBox = faceNode ? localBounds(faceNode) : null;
  const limbs = splitSlimBody(bodyNode);

  const rig: CharacterRig = {
    root,
    regions: {
      torso: [limbs.torso],
      armLeft: [limbs.armLeft],
      armRight: [limbs.armRight],
      legLeft: [limbs.legLeft],
      legRight: [limbs.legRight],
      head: faceNode ? [headNode, faceNode] : [headNode],
    },
    face: faceNode
      ? { node: faceNode, position: faceNode.position.clone(), scale: faceNode.scale.clone() }
      : null,
    armour,
    arms: {
      left: buildArmGroup("left", armour, limbs.armLeft),
      right: buildArmGroup("right", armour, limbs.armRight),
    },
    eyeHeight: faceBox && !faceBox.isEmpty() ? (faceBox.min.y + faceBox.max.y) / 2 : 0,
    missingArmour,
  };

  root.userData[RIG_KEY] = rig;
  return rig;
}
