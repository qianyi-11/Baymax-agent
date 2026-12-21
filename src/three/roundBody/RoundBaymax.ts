import {
  BufferGeometry,
  CatmullRomCurve3,
  Color,
  Group,
  LinearSRGBColorSpace,
  Mesh,
  MeshStandardMaterial,
  SphereGeometry,
  TubeGeometry,
  Vector3,
} from "three";
import type { BodyRegion } from "../modelManifest";

/**
 * Normal (un-armoured) Baymax: a round, soft white body built in code.
 *
 * Why this exists: the white body inside the provided GLB is a slim figure
 * shaped to fit under the armour, not the round inflatable Baymax. This body
 * is what the pet looks like before the armour goes on.
 *
 * Every limb hangs from its own pivot (shoulder, hip, neck), so the parts can
 * be posed individually for waving, walking and so on.
 *
 * All sizes are in model units, on the same scale as the GLB: about 1 unit
 * tall, feet on y = 0, facing +Z. "Left" is the character's own left (+X),
 * matching the GLB's Left_* armour pieces.
 */
const SHAPE = {
  torso: { hipY: 0.125, radius: [0.276, 0.335, 0.235], pear: 0.1 },
  head: { neckY: 0.76, centreAboveNeck: 0.11, radius: [0.167, 0.13, 0.14] },
  arm: { shoulder: [0.262, 0.66, 0], length: 0.17, radius: [0.079, 0.2, 0.086], splay: 0.21 },
  leg: { hip: [0.109, 0.22, 0], length: 0.094, forward: 0.012, radius: [0.105, 0.126, 0.116] },
  eye: { offsetX: 0.059, radius: [0.02, 0.02, 0.008] },
  mouthLineRadius: 0.0034,
} as const;

export interface RoundBaymax {
  root: Group;
  /** Pivot at the hips. Scale it to breathe: the body grows upward from here. */
  torso: Group;
  /** Pivot at the neck. Rotate it to look around. */
  head: Group;
  /** Scale on Y to blink. */
  eyes: Mesh[];
  /** Shoulder pivots. Rotate to swing or raise an arm. */
  armLeft: Group;
  armRight: Group;
  /** Hip pivots. Rotate to step. */
  legLeft: Group;
  legRight: Group;
  /** The same pivots, looked up by body region. */
  parts: Record<BodyRegion, Group>;
  /** Rest values the animator offsets from. */
  rest: {
    neckY: number;
    torsoHeight: number;
    shoulderX: number;
    armSplay: number;
  };
  dispose: () => void;
}

/** A sphere that is a little wider at the bottom than the top, like a pear. */
function createPearGeometry(amount: number): BufferGeometry {
  const geometry = new SphereGeometry(1, 48, 32);
  const position = geometry.attributes.position;
  for (let i = 0; i < position.count; i++) {
    const widen = 1 - amount * position.getY(i);
    position.setX(i, position.getX(i) * widen);
    position.setZ(i, position.getZ(i) * widen);
  }
  geometry.computeVertexNormals();
  return geometry;
}

/** Z of the front surface of an ellipsoid at a given X (and Y = 0). */
function surfaceZ(x: number, radius: readonly [number, number, number]): number {
  return radius[2] * Math.sqrt(Math.max(0, 1 - (x / radius[0]) ** 2));
}

export function createRoundBaymax(): RoundBaymax {
  // One sphere and two materials are shared by every part.
  const sphere = new SphereGeometry(1, 48, 32);
  const pear = createPearGeometry(SHAPE.torso.pear);

  // Same values as the GLB's "Inflatable | Neutral white" and "Face | Soft black".
  const skin = new MeshStandardMaterial({ roughness: 0.43, metalness: 0 });
  skin.color = new Color().setRGB(0.91, 0.91, 0.91, LinearSRGBColorSpace);
  const ink = new MeshStandardMaterial({ roughness: 0.51, metalness: 0 });
  ink.color = new Color().setRGB(0.009, 0.009, 0.009, LinearSRGBColorSpace);

  const root = new Group();
  root.name = "RoundBaymax";

  const blob = (geometry: BufferGeometry, radius: readonly [number, number, number]) => {
    const mesh = new Mesh(geometry, skin);
    mesh.scale.set(radius[0], radius[1], radius[2]);
    return mesh;
  };

  // --- legs (added first so the torso overlaps them) --------------------------
  const makeLeg = (side: 1 | -1) => {
    const pivot = new Group();
    pivot.name = side === 1 ? "Round_Leg_Left" : "Round_Leg_Right";
    pivot.position.set(SHAPE.leg.hip[0] * side, SHAPE.leg.hip[1], SHAPE.leg.hip[2]);
    const mesh = blob(sphere, SHAPE.leg.radius);
    mesh.position.set(0, -SHAPE.leg.length, SHAPE.leg.forward);
    pivot.add(mesh);
    root.add(pivot);
    return pivot;
  };
  const legLeft = makeLeg(1);
  const legRight = makeLeg(-1);

  // --- torso ------------------------------------------------------------------
  const torso = new Group();
  torso.name = "Round_Torso";
  torso.position.set(0, SHAPE.torso.hipY, 0);
  const torsoMesh = blob(pear, SHAPE.torso.radius);
  torsoMesh.position.set(0, SHAPE.torso.radius[1], 0);
  torso.add(torsoMesh);
  root.add(torso);

  // --- arms -------------------------------------------------------------------
  const makeArm = (side: 1 | -1) => {
    const pivot = new Group();
    pivot.name = side === 1 ? "Round_Arm_Left" : "Round_Arm_Right";
    pivot.position.set(SHAPE.arm.shoulder[0] * side, SHAPE.arm.shoulder[1], SHAPE.arm.shoulder[2]);
    pivot.rotation.z = SHAPE.arm.splay * side;
    const mesh = blob(sphere, SHAPE.arm.radius);
    mesh.position.set(0, -SHAPE.arm.length, 0);
    pivot.add(mesh);
    root.add(pivot);
    return pivot;
  };
  const armLeft = makeArm(1);
  const armRight = makeArm(-1);

  // --- head and face ------------------------------------------------------------
  const head = new Group();
  head.name = "Round_Head";
  head.position.set(0, SHAPE.head.neckY, 0);

  const skull = new Group();
  skull.position.set(0, SHAPE.head.centreAboveNeck, 0);
  skull.add(blob(sphere, SHAPE.head.radius));
  head.add(skull);

  const eyes: Mesh[] = [];
  for (const side of [1, -1] as const) {
    const x = SHAPE.eye.offsetX * side;
    const z = surfaceZ(x, SHAPE.head.radius);
    const eye = new Mesh(sphere, ink);
    eye.scale.set(SHAPE.eye.radius[0], SHAPE.eye.radius[1], SHAPE.eye.radius[2]);
    eye.position.set(x, 0, z);
    // Lie flat against the curved surface of the head.
    eye.rotation.y = Math.atan2(x / SHAPE.head.radius[0] ** 2, z / SHAPE.head.radius[2] ** 2);
    skull.add(eye);
    eyes.push(eye);
  }

  // The line joining the eyes follows the curve of the head.
  const linePoints: Vector3[] = [];
  const steps = 12;
  for (let i = 0; i <= steps; i++) {
    const x = SHAPE.eye.offsetX * (-1 + (2 * i) / steps);
    linePoints.push(new Vector3(x, 0, surfaceZ(x, SHAPE.head.radius) + 0.0008));
  }
  const lineGeometry = new TubeGeometry(new CatmullRomCurve3(linePoints), 24, SHAPE.mouthLineRadius, 8);
  skull.add(new Mesh(lineGeometry, ink));

  root.add(head);

  return {
    root,
    torso,
    head,
    eyes,
    armLeft,
    armRight,
    legLeft,
    legRight,
    parts: { torso, head, armLeft, armRight, legLeft, legRight },
    rest: {
      neckY: SHAPE.head.neckY,
      torsoHeight: SHAPE.torso.radius[1] * 2,
      shoulderX: SHAPE.arm.shoulder[0],
      armSplay: SHAPE.arm.splay,
    },
    dispose: () => {
      sphere.dispose();
      pear.dispose();
      lineGeometry.dispose();
      skin.dispose();
      ink.dispose();
    },
  };
}
