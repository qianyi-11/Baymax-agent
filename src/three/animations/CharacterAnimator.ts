import { type Object3D, Quaternion, Vector3 } from "three";
import {
  setNodeInteractive,
  setSlimRegionVisible,
  type ArmGroup,
  type CharacterRig,
} from "../characterRig";
import { BODY_REGIONS, type BodyRegion } from "../modelManifest";
import type { RoundBaymax } from "../roundBody/RoundBaymax";

/**
 * Central animation controller for the character's body.
 *
 * The character has two bodies:
 * - "normal":   the round white body built in code (RoundBaymax).
 * - "armoured": the GLB — a slim white body with the armour pieces around it.
 *
 * Each body is divided into the same six regions (torso, two arms, two legs,
 * head). Normally all six show the same body, but during the armour
 * transformation they are switched one region at a time.
 *
 * Each frame the controller works out one set of motion values (breathing,
 * head turn, blink, hop, wave, sleep, …) and writes the pose of both bodies,
 * so they always stay aligned. Nothing is allocated inside `update`.
 *
 * The armour pieces are moved by ArmourController during a transformation.
 * The one exception is the armoured wave, which swings the left arm's pieces
 * here; `cancelGestures` puts them back before a transformation starts.
 */

export type CharacterMode = "normal" | "armoured";
export type RegionBody = "round" | "slim";

const TWO_PI = Math.PI * 2;

/** Idle tuning, in model units (the character is ~1 unit tall) and radians. */
const IDLE = {
  breathPeriod: 4.2,
  breathWiden: 0.014,
  breathDeepen: 0.022,
  breathRise: 0.008,
  headYaw: 0.07,
  headPitch: 0.018,
  headRoll: 0.016,
  bodySway: 0.007,
  armSwing: 0.03,
  blinkMinGap: 2.6,
  blinkMaxGap: 6.5,
  blinkDuration: 0.16,
  blinkClosedScale: 0.12,
} as const;

const HOP = {
  duration: 0.55,
  height: 0.07,
  squash: 0.07,
} as const;

/** The "ready for armour" pose: arms out, chest up, looking slightly upward. */
const BRACE = {
  armSplay: 0.42,
  torsoRise: 0.025,
  headPitch: -0.1,
  /** Idle motion is mostly held still while braced. */
  idleDamping: 0.75,
} as const;

/** Waving hello with the left arm (the one on the right of the screen). */
const WAVE = {
  duration: 2.5,
  /** Seconds to raise the arm, and to lower it again at the end. */
  raise: 0.4,
  lower: 0.45,
  /** Side-to-side swings per second while the arm is up. */
  frequency: 2.1,
  /** Round body: how far the arm lifts, and how far it swings either way. */
  roundLift: 2.25,
  roundSwing: 0.34,
  /** Armoured body: the arm is a stack of rigid plates, so the lift is smaller. */
  armourLift: 2.15,
  armourSwing: 0.26,
  /** The head leans a little towards the waving arm. */
  headRoll: -0.07,
} as const;

/** Asleep: eyes shut, head nodding forward, slow deep breaths. */
const SLEEP = {
  /** How fast he drifts off and wakes, per second. */
  rate: 1.3,
  breathPeriod: 6.4,
  breathBoost: 0.9,
  headPitch: 0.3,
  headRoll: 0.11,
  slump: 0.022,
  /** Extra whole-body swell per breath, so the rigid armoured form breathes too. */
  bodyBreath: 0.006,
  armDrop: 0.07,
} as const;

/**
 * How far each round part shrinks when fully squeezed (squeeze = 1), so it
 * matches the slim part that replaces it under the armour.
 */
const SQUEEZE_SCALE: Record<BodyRegion, readonly [number, number, number]> = {
  torso: [0.72, 1, 0.62],
  head: [0.5, 0.5, 0.5],
  armLeft: [0.75, 1, 0.75],
  armRight: [0.75, 1, 0.75],
  legLeft: [0.8, 1, 0.8],
  legRight: [0.8, 1, 0.8],
};

/** The squeezed round head rises to where the helmet sits. */
const SQUEEZE_HEAD_LIFT = 0.13;

/**
 * While the torso is already slim but the limbs are still round, the round
 * limbs are pulled in to meet it: legs stretch upward (feet stay planted) and
 * arms move inward. Without this they would float beside the narrow torso.
 */
const SLIM_TORSO_FIT = {
  legStretch: 0.32,
  armInset: 0.035,
  /** How fast the fit blends in and out, per second. */
  rate: 7,
} as const;

/** How quickly a jolt dies away (larger = shorter). */
const JOLT_DECAY = 16;

const Z_AXIS = new Vector3(0, 0, 1);

const lerp = (from: number, to: number, amount: number) => from + (to - from) * amount;
const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
const smooth = (t: number) => t * t * (3 - 2 * t);

export class CharacterAnimator {
  /** 0 disables idle motion, 1 is the normal amount. */
  idleAmount = 1;
  /** Multiplies how fast time passes for the animations. */
  speed = 1;
  /** 0 = relaxed, 1 = fully in the "ready for armour" pose. */
  brace = 0;
  /**
   * Per region: 0 = normal round shape, 1 = squeezed down to the slim shape.
   * Values below 0 over-inflate slightly (used for the bounce when armour comes off).
   */
  readonly squeeze: Record<BodyRegion, number> = {
    torso: 0,
    armLeft: 0,
    armRight: 0,
    legLeft: 0,
    legRight: 0,
    head: 0,
  };

  private armoured: CharacterRig | null = null;
  private readonly regionBody: Record<BodyRegion, RegionBody> = {
    torso: "round",
    armLeft: "round",
    armRight: "round",
    legLeft: "round",
    legRight: "round",
    head: "round",
  };

  private readonly legRestY: number;
  /** 0 = round torso, 1 = slim torso (blended so the limbs do not snap). */
  private slimTorsoFit = 0;

  private time = 0;
  private breathPhase = 0;
  private hopTime = -1;
  private waveTime = -1;
  private joltAmount = 0;
  private nextBlinkAt: number;
  private blinkStartedAt = -1;

  private sleeping = false;
  /** 0 = awake, 1 = fully asleep. */
  private sleepAmount = 0;
  /** True while the armoured arm's pieces are away from their rest pose. */
  private armouredArmPosed = false;

  // Motion values for the current frame, shared by both bodies.
  private breath = 0;
  private sway = 0;
  private headPitch = 0;
  private headYaw = 0;
  private headRoll = 0;
  private armSwing = 0;
  private armDrop = 0;
  private eyeScale = 1;
  private liftNow = 0;
  private squash = 0;
  /** 0 = arm down, 1 = arm fully raised for a wave. */
  private waveRaise = 0;
  /** -1..1, the side-to-side swing while the arm is up. */
  private waveSwing = 0;

  private readonly scratchQuaternion = new Quaternion();

  constructor(private readonly round: RoundBaymax) {
    this.nextBlinkAt = this.randomBlinkGap();
    this.legRestY = round.legLeft.position.y;
    this.applyVisibility();
  }

  /** True once the armoured model has loaded and can be shown. */
  get armourAvailable(): boolean {
    return this.armoured !== null;
  }

  /** How far the feet are off the ground right now. */
  get lift(): number {
    return this.liftNow;
  }

  get isSleeping(): boolean {
    return this.sleeping;
  }

  get isWaving(): boolean {
    return this.waveTime >= 0;
  }

  /** Hands over the loaded GLB (or null if it was unloaded). */
  attachArmoured(rig: CharacterRig | null): void {
    this.cancelGestures();
    this.armoured = rig;
    if (!rig) {
      for (const region of BODY_REGIONS) this.regionBody[region] = "round";
    }
    this.applyVisibility();
  }

  /**
   * Switches the whole body at once, with no animation. Also resets squeeze
   * and brace. Does not touch the armour pieces. Returns false if the
   * armoured model is not available.
   */
  setMode(mode: CharacterMode): boolean {
    if (mode === "armoured" && !this.armoured) return false;
    for (const region of BODY_REGIONS) {
      this.regionBody[region] = mode === "armoured" ? "slim" : "round";
      this.squeeze[region] = 0;
    }
    this.brace = 0;
    this.applyVisibility();
    return true;
  }

  /** Shows one region as the round or the slim body (used mid-transformation). */
  setRegionBody(region: BodyRegion, body: RegionBody): void {
    if (body === "slim" && !this.armoured) return;
    this.regionBody[region] = body;
    this.applyVisibility();
  }

  /** Plays the short "happy hop" reaction. Restarts if already playing. */
  hop(): void {
    this.hopTime = 0;
  }

  /** Waves hello with the left arm. Returns false if he is already waving. */
  wave(): boolean {
    if (this.waveTime >= 0) return false;
    this.waveTime = 0;
    return true;
  }

  /** Sends him to sleep or wakes him. The change is gradual. */
  setSleeping(sleeping: boolean): void {
    this.sleeping = sleeping;
  }

  /**
   * Stops a wave at once and puts the armoured arm back exactly where the
   * model has it. Must be called before the armour pieces are animated by
   * anything else (the transformation reads their positions as its start).
   */
  cancelGestures(): void {
    this.waveTime = -1;
    this.waveRaise = 0;
    this.waveSwing = 0;
    const arm = this.armoured?.arms.left;
    if (arm && this.armouredArmPosed) resetArm(arm);
    this.armouredArmPosed = false;
  }

  /** A quick whole-body flinch, e.g. when an armour piece clamps on. 0.03 is a firm knock. */
  jolt(strength: number): void {
    this.joltAmount = Math.max(this.joltAmount, strength);
  }

  /** Advances all animation by `delta` seconds and writes the pose to both bodies. */
  update(delta: number): void {
    // A long pause (hidden window, breakpoint) must not turn into a huge jump.
    const step = Math.min(delta, 0.1) * this.speed;
    this.time += step;

    this.computeMotion(step);
    this.applyToRound();
    if (this.armoured) this.applyToArmoured(this.armoured);
  }

  // ---------------------------------------------------------------------------

  private computeMotion(step: number): void {
    const t = this.time;

    // Drift towards asleep or awake.
    const sleepStep = SLEEP.rate * step;
    const sleepTarget = this.sleeping ? 1 : 0;
    this.sleepAmount += Math.max(-sleepStep, Math.min(sleepStep, sleepTarget - this.sleepAmount));
    const asleep = smooth(this.sleepAmount);
    const awake = 1 - asleep;

    const amount = this.idleAmount * (1 - BRACE.idleDamping * this.brace);
    // Looking around and swaying stop when asleep; breathing slows and deepens.
    const lively = amount * awake;

    // The breath has its own clock so its speed can change without a jump.
    const breathPeriod = lerp(IDLE.breathPeriod, SLEEP.breathPeriod, asleep);
    this.breathPhase = (this.breathPhase + (step / breathPeriod) * TWO_PI) % TWO_PI;
    this.breath = Math.sin(this.breathPhase) * amount * (1 + SLEEP.breathBoost * asleep);

    this.sway = IDLE.bodySway * Math.sin(t * 0.55) * lively;
    this.headPitch =
      IDLE.headPitch * Math.sin(t * 0.41 + 1.3) * lively +
      BRACE.headPitch * this.brace +
      SLEEP.headPitch * asleep;
    this.headYaw = IDLE.headYaw * Math.sin(t * 0.23) * lively;
    this.headRoll = IDLE.headRoll * Math.sin(t * 0.33 + 0.6) * lively + SLEEP.headRoll * asleep;
    this.armSwing = IDLE.armSwing * Math.sin(t * 0.5 + 0.4) * lively;
    this.armDrop = SLEEP.armDrop * asleep;

    const fitTarget = this.regionBody.torso === "slim" ? 1 : 0;
    const fitStep = SLIM_TORSO_FIT.rate * step;
    this.slimTorsoFit += Math.max(-fitStep, Math.min(fitStep, fitTarget - this.slimTorsoFit));

    // Wave: raise the arm, swing it, lower it.
    this.waveRaise = 0;
    this.waveSwing = 0;
    if (this.waveTime >= 0) {
      this.waveTime += step;
      const w = this.waveTime;
      if (w >= WAVE.duration) {
        this.waveTime = -1;
      } else {
        const up = smooth(clamp01(w / WAVE.raise));
        const down = 1 - smooth(clamp01((w - (WAVE.duration - WAVE.lower)) / WAVE.lower));
        this.waveRaise = up * down;
        this.waveSwing = w > WAVE.raise ? Math.sin((w - WAVE.raise) * TWO_PI * WAVE.frequency) : 0;
        this.headRoll += WAVE.headRoll * this.waveRaise;
      }
    }

    // Hop: anticipation squash, jump, landing squash.
    this.liftNow = 0;
    this.squash = SLEEP.slump * asleep - SLEEP.bodyBreath * asleep * Math.sin(this.breathPhase);
    if (this.hopTime >= 0) {
      this.hopTime += step;
      const p = this.hopTime / HOP.duration;
      if (p >= 1) {
        this.hopTime = -1;
      } else {
        // Airborne between 20% and 80% of the hop; squashed at both ends.
        const air = p > 0.2 && p < 0.8 ? Math.sin(((p - 0.2) / 0.6) * Math.PI) : 0;
        const ground =
          p <= 0.2 ? Math.sin((p / 0.2) * Math.PI) : p >= 0.8 ? Math.sin(((p - 0.8) / 0.2) * Math.PI) : 0;
        this.liftNow = HOP.height * air;
        this.squash += HOP.squash * ground - HOP.squash * 0.5 * air;
      }
    }

    // Jolt: a brief squash that dies away quickly.
    if (this.joltAmount > 0.0005) {
      this.squash += this.joltAmount;
      this.joltAmount *= Math.exp(-JOLT_DECAY * step);
    } else {
      this.joltAmount = 0;
    }

    // Blink (awake only). Asleep, the eyes stay shut.
    this.eyeScale = 1;
    if (this.idleAmount > 0) {
      if (this.blinkStartedAt < 0 && t >= this.nextBlinkAt) this.blinkStartedAt = t;
      if (this.blinkStartedAt >= 0) {
        const p = (t - this.blinkStartedAt) / IDLE.blinkDuration;
        if (p >= 1) {
          this.blinkStartedAt = -1;
          this.nextBlinkAt = t + this.randomBlinkGap();
        } else {
          this.eyeScale = 1 - (1 - IDLE.blinkClosedScale) * Math.sin(p * Math.PI);
        }
      }
    }
    this.eyeScale = lerp(this.eyeScale, IDLE.blinkClosedScale, asleep);
  }

  /** Whole-character motion. Both roots sit on the ground at the feet, so they stay aligned. */
  private applyToRoot(root: Object3D): void {
    root.position.y = this.liftNow;
    root.rotation.z = this.sway;
    root.scale.set(1 + this.squash * 0.6, 1 - this.squash, 1 + this.squash * 0.6);
  }

  private applyToRound(): void {
    const r = this.round;
    const s = this.squeeze;

    this.applyToRoot(r.root);

    // Breathing: the torso swells and grows upward from the hips.
    const widen = 1 + IDLE.breathWiden * this.breath;
    const rise = 1 + IDLE.breathRise * this.breath + BRACE.torsoRise * this.brace;
    const deepen = 1 + IDLE.breathDeepen * this.breath;
    const torsoSqueeze = SQUEEZE_SCALE.torso;
    r.torso.scale.set(
      widen * lerp(1, torsoSqueeze[0], s.torso),
      rise * lerp(1, torsoSqueeze[1], s.torso),
      deepen * lerp(1, torsoSqueeze[2], s.torso),
    );

    // The head rides on top of the torso and looks around a little.
    r.head.position.y = r.rest.neckY + r.rest.torsoHeight * (rise - 1) + SQUEEZE_HEAD_LIFT * s.head;
    r.head.rotation.set(this.headPitch, this.headYaw, this.headRoll);
    r.head.scale.setScalar(lerp(1, SQUEEZE_SCALE.head[0], s.head));

    // Arms are pushed out slightly as the body swells, sway gently, lift when
    // braced and hang closer when asleep. The left one also waves.
    const splay = r.rest.armSplay + 0.03 * this.breath + BRACE.armSplay * this.brace - this.armDrop;
    const wave = this.waveRaise * (WAVE.roundLift + WAVE.roundSwing * this.waveSwing);
    const shoulderX = r.rest.shoulderX * widen - SLIM_TORSO_FIT.armInset * this.slimTorsoFit;
    r.armLeft.position.x = shoulderX;
    r.armRight.position.x = -shoulderX;
    r.armLeft.rotation.set(this.armSwing * (1 - this.waveRaise), 0, splay + wave);
    r.armRight.rotation.set(-this.armSwing, 0, -splay);
    this.scalePart(r.armLeft, "armLeft");
    this.scalePart(r.armRight, "armRight");

    // Legs hang from the hip, so stretching them means raising the hip by the
    // same proportion: the feet stay on the ground and the tops rise.
    const legStretch = 1 + SLIM_TORSO_FIT.legStretch * this.slimTorsoFit;
    this.scalePart(r.legLeft, "legLeft");
    this.scalePart(r.legRight, "legRight");
    r.legLeft.scale.y *= legStretch;
    r.legRight.scale.y *= legStretch;
    r.legLeft.position.y = this.legRestY * legStretch;
    r.legRight.position.y = this.legRestY * legStretch;

    for (const eye of r.eyes) eye.scale.y = eye.scale.x * this.eyeScale;
  }

  private scalePart(part: Object3D, region: BodyRegion): void {
    const target = SQUEEZE_SCALE[region];
    const amount = this.squeeze[region];
    part.scale.set(lerp(1, target[0], amount), lerp(1, target[1], amount), lerp(1, target[2], amount));
  }

  private applyToArmoured(rig: CharacterRig): void {
    // The slim body is rigid inside its armour: it mostly moves as a whole.
    this.applyToRoot(rig.root);

    // The eyes still blink (and close) behind the visor.
    const face = rig.face;
    if (face) {
      face.node.scale.set(face.scale.x, face.scale.y * this.eyeScale, face.scale.z);
      // Squash the eyes around their own centre rather than the head's centre.
      face.node.position.y = face.position.y + rig.eyeHeight * (1 - this.eyeScale);
    }

    // Wave: the left arm's plates and the arm inside them swing together
    // around the shoulder. Only touched while waving, so a transformation
    // (which moves the same plates) is never fought.
    const arm = rig.arms.left;
    if (!arm) return;
    if (this.waveRaise > 0) {
      const angle = this.waveRaise * (WAVE.armourLift + WAVE.armourSwing * this.waveSwing);
      this.scratchQuaternion.setFromAxisAngle(Z_AXIS, angle);
      for (const part of arm.parts) {
        part.node.position
          .copy(part.position)
          .sub(arm.pivot)
          .applyQuaternion(this.scratchQuaternion)
          .add(arm.pivot);
        part.node.quaternion.copy(this.scratchQuaternion).multiply(part.quaternion);
      }
      this.armouredArmPosed = true;
    } else if (this.armouredArmPosed) {
      resetArm(arm);
      this.armouredArmPosed = false;
    }
  }

  /** Shows each region's current body; hidden parts also stop catching clicks. */
  private applyVisibility(): void {
    const rig = this.armoured;
    for (const region of BODY_REGIONS) {
      const slim = this.regionBody[region] === "slim" && rig !== null;
      setNodeInteractive(this.round.parts[region], !slim);
      if (rig) setSlimRegionVisible(rig, region, slim);
    }
  }

  private randomBlinkGap(): number {
    return IDLE.blinkMinGap + Math.random() * (IDLE.blinkMaxGap - IDLE.blinkMinGap);
  }
}

/** Puts an arm's pieces back exactly where the model has them. */
function resetArm(arm: ArmGroup): void {
  for (const part of arm.parts) {
    part.node.position.copy(part.position);
    part.node.quaternion.copy(part.quaternion);
  }
}
