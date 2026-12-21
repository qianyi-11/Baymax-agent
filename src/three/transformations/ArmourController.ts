import {
  type AnimationAction,
  type AnimationClip,
  AnimationMixer,
  Box3,
  LoopOnce,
  Mesh,
  type Object3D,
  Vector3,
} from "three";
import type { CharacterAnimator } from "../animations/CharacterAnimator";
import { setNodeInteractive, type CharacterRig } from "../characterRig";
import {
  ANIMATION_CLIPS,
  BODY_REGIONS,
  REGION_TRIGGER,
  type ArmourNodeName,
  type BodyRegion,
} from "../modelManifest";

/**
 * The armour transformation.
 *
 * Assembling: each of the 22 armour pieces appears, flies in along the path
 * baked into the model's "Assemble" clip, and clamps on. As each region's
 * armour lands, that part of the round body is squeezed and replaced by the
 * slim body underneath. Disassembling plays the "Disassemble" clip and does
 * the reverse, ending with round Baymax.
 *
 * Who moves what:
 * - position and rotation of every piece: the baked clip (via AnimationMixer);
 * - visibility and scale of every piece: this class;
 * - the two bodies (squeeze, brace, which region shows which body): the
 *   CharacterAnimator, told what to do from here.
 */

export type ArmourState = "normal" | "assembling" | "armoured" | "disassembling";

export interface ArmourEvents {
  onStateChange?: (state: ArmourState) => void;
  /** `order` counts pieces as they land: 0 for the first, 21 for the last. */
  onPieceAttached?: (name: ArmourNodeName, worldPosition: Vector3, order: number) => void;
  onPieceDetached?: (name: ArmourNodeName, worldPosition: Vector3, order: number) => void;
}

const TUNING = {
  /** Playback speed of the baked clips (1 = as authored in Blender). */
  speed: 1,
  /**
   * The baked start positions are scaled towards the body by this factor so
   * the whole flight stays inside the pet window.
   */
  travelScale: 0.8,
  /** Time kept after the last piece stops, before the sequence is considered finished. */
  settle: 0.35,
  /** A piece grows from `minScale` to full size over this fraction of its flight. */
  growFraction: 0.4,
  minScale: 0.12,
  /** Brief over-scale when a piece clamps on. */
  punch: 0.09,
  punchDecay: 14,
  /** How hard the body flinches when a piece lands. */
  jolt: 0.018,
  /** Seconds over which Baymax moves into the "ready" pose, and back out. */
  braceIn: 0.5,
  braceOut: 0.45,
  /** Seconds a round part spends squeezing before its armour lands. */
  squeezeLead: 0.34,
  /** Seconds a round part takes to bounce back when its armour leaves. */
  relax: 0.5,
} as const;

interface Piece {
  name: ArmourNodeName;
  node: Object3D;
  /** Centre of the piece's geometry in its own space (where effects are shown). */
  centre: Vector3;
  /** When the piece starts and stops moving within the clip, in seconds. */
  start: number;
  end: number;
  shown: boolean;
  fired: boolean;
}

interface Sequence {
  action: AnimationAction;
  duration: number;
  pieces: Piece[];
  /** When each body region swaps between round and slim. */
  swapAt: Record<BodyRegion, number>;
}

const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
const easeOutCubic = (t: number) => 1 - (1 - t) ** 3;
const easeInQuad = (t: number) => t * t;
const smooth = (t: number) => t * t * (3 - 2 * t);
/** Overshoots past 1 before settling: used for the "boing" when a part re-inflates. */
const easeOutBack = (t: number) => {
  const c1 = 1.70158;
  return 1 + (c1 + 1) * (t - 1) ** 3 + c1 * (t - 1) ** 2;
};

export class ArmourController {
  private currentState: ArmourState = "normal";
  private readonly mixer: AnimationMixer;
  private readonly sequences: { assemble: Sequence | null; disassemble: Sequence | null };
  private active: Sequence | null = null;
  private time = 0;
  private landed = 0;
  private readonly swapped: Record<BodyRegion, boolean> = {
    torso: false,
    armLeft: false,
    armRight: false,
    legLeft: false,
    legRight: false,
    head: false,
  };
  private readonly scratch = new Vector3();

  constructor(
    private readonly rig: CharacterRig,
    clips: AnimationClip[],
    private readonly animator: CharacterAnimator,
    private readonly events: ArmourEvents = {},
  ) {
    this.mixer = new AnimationMixer(rig.root);
    this.sequences = {
      assemble: this.prepare(clips, ANIMATION_CLIPS.assemble, true),
      disassemble: this.prepare(clips, ANIMATION_CLIPS.disassemble, false),
    };
    this.showAllPieces(false);
  }

  get state(): ArmourState {
    return this.currentState;
  }

  /** Clip names the model was expected to contain but does not. */
  get missingClips(): string[] {
    const missing: string[] = [];
    if (!this.sequences.assemble) missing.push(ANIMATION_CLIPS.assemble);
    if (!this.sequences.disassemble) missing.push(ANIMATION_CLIPS.disassemble);
    return missing;
  }

  /**
   * Starts assembling (from normal) or disassembling (from armoured).
   * Returns false while a transformation is already running.
   */
  toggle(): boolean {
    if (this.currentState === "normal") {
      this.begin("assembling", this.sequences.assemble);
      return true;
    }
    if (this.currentState === "armoured") {
      this.begin("disassembling", this.sequences.disassemble);
      return true;
    }
    return false;
  }

  /** Jumps straight to a mode with no animation (e.g. to restore a saved preference). */
  setInstant(armoured: boolean): void {
    this.animator.cancelGestures();
    this.mixer.stopAllAction();
    this.active = null;
    this.showAllPieces(armoured);
    this.animator.setMode(armoured ? "armoured" : "normal");
    this.setState(armoured ? "armoured" : "normal");
  }

  update(delta: number): void {
    const sequence = this.active;
    if (!sequence) return;

    const assembling = this.currentState === "assembling";
    this.time = Math.min(this.time + Math.min(delta, 0.1) * TUNING.speed, sequence.duration);
    const t = this.time;

    // Position and rotation of every piece come from the baked clip.
    sequence.action.time = t;
    this.mixer.update(0);

    if (assembling) this.updateBrace(t, sequence);
    for (const piece of sequence.pieces) {
      if (assembling) this.updateArriving(piece, t);
      else this.updateLeaving(piece, t);
    }
    for (const region of BODY_REGIONS) {
      if (assembling) this.updateRegionArmouring(region, t, sequence.swapAt[region]);
      else this.updateRegionReleasing(region, t, sequence.swapAt[region]);
    }

    if (t >= sequence.duration) this.finish(assembling);
  }

  /**
   * Stops everything, hides the armour and returns Baymax to his normal round
   * form. Call when the model is unloaded.
   */
  dispose(): void {
    this.animator.cancelGestures();
    this.mixer.stopAllAction();
    this.mixer.uncacheRoot(this.rig.root);
    this.active = null;
    this.showAllPieces(false);
    this.animator.setMode("normal");
    this.setState("normal");
  }

  // ---------------------------------------------------------------------------

  private begin(state: "assembling" | "disassembling", sequence: Sequence | null): void {
    if (!sequence) {
      // The model has no clip for this direction: switch without animation.
      this.setInstant(state === "assembling");
      return;
    }

    // A wave moves some of the same pieces; they must be back in place before
    // the clip takes them over.
    this.animator.cancelGestures();
    this.mixer.stopAllAction();
    this.active = sequence;
    this.time = 0;
    this.landed = 0;
    for (const region of BODY_REGIONS) this.swapped[region] = false;
    for (const piece of sequence.pieces) {
      piece.fired = false;
      piece.node.scale.setScalar(1);
      this.show(piece, state === "disassembling");
    }

    sequence.action.reset();
    sequence.action.play();
    if (state === "disassembling") this.animator.jolt(TUNING.jolt * 1.5);
    this.setState(state);
  }

  private finish(assembled: boolean): void {
    // Stopping the clip puts every piece back in its attached pose.
    this.mixer.stopAllAction();
    this.active = null;
    this.showAllPieces(assembled);
    this.animator.setMode(assembled ? "armoured" : "normal");
    this.setState(assembled ? "armoured" : "normal");
  }

  private setState(state: ArmourState): void {
    if (state === this.currentState) return;
    this.currentState = state;
    this.events.onStateChange?.(state);
  }

  private updateBrace(t: number, sequence: Sequence): void {
    const release = sequence.swapAt.torso;
    const rampIn = smooth(clamp01(t / TUNING.braceIn));
    const rampOut = 1 - smooth(clamp01((t - release) / TUNING.braceOut));
    this.animator.brace = rampIn * rampOut;
  }

  /** Assembling: hidden, then growing while it flies in, then clamped on. */
  private updateArriving(piece: Piece, t: number): void {
    if (t < piece.start) {
      this.show(piece, false);
      return;
    }
    this.show(piece, true);

    if (t < piece.end) {
      const flight = (t - piece.start) / (piece.end - piece.start);
      const grow = easeOutCubic(clamp01(flight / TUNING.growFraction));
      piece.node.scale.setScalar(TUNING.minScale + (1 - TUNING.minScale) * grow);
      return;
    }

    if (!piece.fired) {
      piece.fired = true;
      this.animator.jolt(TUNING.jolt);
      this.events.onPieceAttached?.(piece.name, this.worldCentre(piece), this.landed++);
    }
    piece.node.scale.setScalar(1 + TUNING.punch * Math.exp(-(t - piece.end) * TUNING.punchDecay));
  }

  /** Disassembling: attached, then shrinking as it flies away, then hidden. */
  private updateLeaving(piece: Piece, t: number): void {
    if (t < piece.start) return;

    if (!piece.fired) {
      piece.fired = true;
      this.events.onPieceDetached?.(piece.name, this.worldCentre(piece), this.landed++);
    }

    if (t >= piece.end) {
      this.show(piece, false);
      return;
    }
    const flight = (t - piece.start) / (piece.end - piece.start);
    const shrink = easeInQuad(clamp01((flight - (1 - TUNING.growFraction)) / TUNING.growFraction));
    piece.node.scale.setScalar(1 - (1 - TUNING.minScale) * shrink);
  }

  /** Assembling: squeeze the round part, then swap it for the slim one as the armour lands. */
  private updateRegionArmouring(region: BodyRegion, t: number, swapAt: number): void {
    if (this.swapped[region]) return;
    if (t >= swapAt) {
      this.swapped[region] = true;
      this.animator.squeeze[region] = 0;
      this.animator.setRegionBody(region, "slim");
      return;
    }
    this.animator.squeeze[region] = easeInQuad(clamp01((t - (swapAt - TUNING.squeezeLead)) / TUNING.squeezeLead));
  }

  /** Disassembling: as the armour leaves, bring the round part back and let it bounce out. */
  private updateRegionReleasing(region: BodyRegion, t: number, swapAt: number): void {
    if (t < swapAt) return;
    if (!this.swapped[region]) {
      this.swapped[region] = true;
      this.animator.setRegionBody(region, "round");
    }
    const progress = (t - swapAt) / TUNING.relax;
    this.animator.squeeze[region] = progress >= 1 ? 0 : 1 - easeOutBack(progress);
  }

  private show(piece: Piece, visible: boolean): void {
    if (piece.shown === visible) return;
    piece.shown = visible;
    setNodeInteractive(piece.node, visible);
  }

  private showAllPieces(visible: boolean): void {
    for (const node of this.rig.armour.values()) {
      node.scale.setScalar(1);
      setNodeInteractive(node, visible);
    }
    for (const sequence of [this.sequences.assemble, this.sequences.disassemble]) {
      if (sequence) for (const piece of sequence.pieces) piece.shown = visible;
    }
  }

  private worldCentre(piece: Piece): Vector3 {
    return piece.node.localToWorld(this.scratch.copy(piece.centre));
  }

  /**
   * Reads a baked clip: finds when each piece moves, shortens its flight path
   * and works out when each body region should swap.
   */
  private prepare(clips: AnimationClip[], clipName: string, assembling: boolean): Sequence | null {
    const original = clips.find((clip) => clip.name === clipName);
    if (!original) {
      console.warn(`[armour] the model has no "${clipName}" animation; switching will be instant`);
      return null;
    }

    const clip = original.clone();
    const pieces: Piece[] = [];
    let lastMotion = 0;

    for (const [name, node] of this.rig.armour) {
      const track = clip.tracks.find((candidate) => candidate.name === `${node.name}.position`);
      let start = 0;
      let end = 0;

      if (track) {
        const { times, values } = track;
        const keys = times.length;
        let firstChange = -1;
        let lastChange = -1;
        for (let key = 1; key < keys; key++) {
          const moved =
            Math.abs(values[key * 3] - values[key * 3 - 3]) > 1e-5 ||
            Math.abs(values[key * 3 + 1] - values[key * 3 - 2]) > 1e-5 ||
            Math.abs(values[key * 3 + 2] - values[key * 3 - 1]) > 1e-5;
          if (moved) {
            if (firstChange < 0) firstChange = key - 1;
            lastChange = key;
          }
        }
        if (firstChange >= 0) {
          start = times[firstChange];
          end = times[lastChange];
        }

        // Pull the far end of the flight path towards the attached position.
        const attached = assembling ? (keys - 1) * 3 : 0;
        const ax = values[attached];
        const ay = values[attached + 1];
        const az = values[attached + 2];
        for (let i = 0; i < values.length; i += 3) {
          values[i] = ax + (values[i] - ax) * TUNING.travelScale;
          values[i + 1] = ay + (values[i + 1] - ay) * TUNING.travelScale;
          values[i + 2] = az + (values[i + 2] - az) * TUNING.travelScale;
        }
      }

      const box = new Box3();
      node.traverse((child) => {
        if (child instanceof Mesh) {
          child.geometry.computeBoundingBox();
          if (child.geometry.boundingBox) box.union(child.geometry.boundingBox);
        }
      });

      lastMotion = Math.max(lastMotion, end);
      pieces.push({
        name,
        node,
        centre: box.isEmpty() ? new Vector3() : box.getCenter(new Vector3()),
        start,
        end,
        shown: false,
        fired: false,
      });
    }

    const swapAt = {} as Record<BodyRegion, number>;
    for (const region of BODY_REGIONS) {
      const trigger = pieces.find((piece) => piece.name === REGION_TRIGGER[region]);
      swapAt[region] = trigger ? (assembling ? trigger.end : trigger.start) : 0;
    }

    const action = this.mixer.clipAction(clip);
    action.setLoop(LoopOnce, 1);
    action.clampWhenFinished = true;

    return {
      action,
      duration: Math.min(clip.duration, lastMotion + TUNING.settle),
      pieces,
      swapAt,
    };
  }
}
