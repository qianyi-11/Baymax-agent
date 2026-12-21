import {
  Suspense,
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  type Ref,
} from "react";
import { useFrame, useLoader, useThree, type ThreeEvent } from "@react-three/fiber";
import type { AnimationClip } from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import type { PointerLike } from "../../hooks/usePetPointer";
import { sound } from "../../services/soundService";
import { CharacterAnimator } from "../../three/animations/CharacterAnimator";
import { buildCharacterRig, resetToRestPose, type CharacterRig } from "../../three/characterRig";
import { BAYMAX_MODEL_URL } from "../../three/modelManifest";
import { createRoundBaymax } from "../../three/roundBody/RoundBaymax";
import { ArmourController, type ArmourState } from "../../three/transformations/ArmourController";
import { ArmourEffects, ATTACH_COLOR, DETACH_COLOR } from "../../three/transformations/ArmourEffects";
import { ErrorBoundary } from "./ErrorBoundary";

/** Why an armour toggle did or did not start. */
export type ToggleResult = "started" | "busy" | "unavailable";

/** What the rest of the app can ask the character to do. */
export interface CharacterHandle {
  hop: () => void;
  toggleArmour: () => ToggleResult;
  /** Waves hello. Returns false if he cannot right now (mid-transformation or already waving). */
  wave: () => boolean;
  /** Sends him to sleep or wakes him. */
  setSleeping: (sleeping: boolean) => void;
}

interface BaymaxCharacterProps {
  ref?: Ref<CharacterHandle>;
  onPointerDown: (event: PointerLike) => void;
  onArmourStateChange: (state: ArmourState) => void;
  /** Called if the armoured GLB cannot be loaded. The round body keeps working. */
  onArmourModelError: (error: unknown) => void;
}

interface LoadedModel {
  rig: CharacterRig;
  clips: AnimationClip[];
}

const setCursor = (cursor: string) => {
  document.body.style.cursor = cursor;
};

/**
 * The armoured form: the user's GLB (slim white body plus 22 armour pieces).
 * Loaded in the background and kept hidden until the armour goes on.
 *
 * Suspends while loading and throws if the file cannot be used.
 */
function ArmouredModel({ onModel }: { onModel: (model: LoadedModel | null) => void }) {
  const gltf = useLoader(GLTFLoader, BAYMAX_MODEL_URL);
  const rig = useMemo(() => buildCharacterRig(gltf.scene), [gltf]);

  // Before the first paint, so the armoured body never flashes on screen.
  useLayoutEffect(() => {
    if (rig.missingArmour.length > 0) {
      console.warn("[pet] armour pieces missing from the model:", rig.missingArmour.join(", "));
    }
    onModel({ rig, clips: gltf.animations });
    return () => {
      onModel(null);
      resetToRestPose(rig);
    };
  }, [rig, gltf, onModel]);

  return <primitive object={gltf.scene} />;
}

/**
 * Baymax: the round body for normal mode, the armoured GLB standing by, and
 * the transformation between them.
 *
 * The round body is built in code and appears immediately, so the pet is
 * usable even while (or if) the GLB fails to load.
 */
export function BaymaxCharacter({
  ref,
  onPointerDown,
  onArmourStateChange,
  onArmourModelError,
}: BaymaxCharacterProps) {
  const round = useMemo(() => createRoundBaymax(), []);
  const animator = useMemo(() => new CharacterAnimator(round), [round]);
  const effects = useMemo(() => new ArmourEffects(), []);
  const armour = useRef<ArmourController | null>(null);
  /** Development only: freezes time so single frames can be inspected. */
  const held = useRef(false);

  const onStateChange = useRef(onArmourStateChange);
  onStateChange.current = onArmourStateChange;

  useEffect(() => () => round.dispose(), [round]);
  useEffect(() => () => effects.dispose(), [effects]);
  useEffect(() => () => setCursor(""), []);

  const handleModel = useCallback(
    (model: LoadedModel | null) => {
      armour.current?.dispose();
      armour.current = null;
      animator.attachArmoured(model?.rig ?? null);
      if (!model) return;

      armour.current = new ArmourController(model.rig, model.clips, animator, {
        onStateChange: (state) => {
          if (state === "armoured") {
            sound.powerUp();
            animator.hop();
          } else if (state === "normal") {
            sound.powerDown();
          }
          onStateChange.current(state);
        },
        onPieceAttached: (_name, position, order) => {
          effects.burst(position, 0.42, ATTACH_COLOR);
          sound.attach(order);
        },
        onPieceDetached: (_name, position, order) => {
          effects.burst(position, 0.3, DETACH_COLOR);
          sound.detach(order);
        },
      });
    },
    [animator, effects],
  );

  // Development aid: inspect and single-step the character from the console.
  const gl = useThree((state) => state.gl);
  const scene = useThree((state) => state.scene);
  const camera = useThree((state) => state.camera);
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const debug = {
      round,
      animator,
      /** While true, time only moves when `advance` is called. */
      get hold() {
        return held.current;
      },
      set hold(value: boolean) {
        held.current = value;
      },
      get armour() {
        return armour.current;
      },
      /** Advances the simulation by `seconds` and draws one frame. */
      advance: (seconds: number) => {
        const step = 1 / 60;
        for (let elapsed = 0; elapsed < seconds; elapsed += step) {
          armour.current?.update(step);
          animator.update(step);
          effects.update(step);
        }
        gl.render(scene, camera);
      },
    };
    (window as unknown as { __baymax?: typeof debug }).__baymax = debug;
    return () => {
      delete (window as unknown as { __baymax?: typeof debug }).__baymax;
    };
  }, [round, animator, effects, gl, scene, camera]);

  useImperativeHandle(
    ref,
    () => ({
      hop: () => animator.hop(),
      toggleArmour: () => {
        if (!armour.current) return "unavailable";
        return armour.current.toggle() ? "started" : "busy";
      },
      wave: () => {
        const state = armour.current?.state;
        if (state === "assembling" || state === "disassembling") return false;
        return animator.wave();
      },
      setSleeping: (sleeping) => animator.setSleeping(sleeping),
    }),
    [animator],
  );

  useFrame((_, delta) => {
    if (held.current) return;
    // The armour controller goes first: it tells the animator how to pose the body.
    armour.current?.update(delta);
    animator.update(delta);
    effects.update(delta);
  });

  return (
    <group
      onPointerDown={(event: ThreeEvent<PointerEvent>) => {
        // Only the nearest surface under the cursor should respond.
        event.stopPropagation();
        onPointerDown(event.nativeEvent);
      }}
      onPointerOver={(event: ThreeEvent<PointerEvent>) => {
        event.stopPropagation();
        setCursor("grab");
      }}
      onPointerOut={() => setCursor("")}
    >
      <primitive object={round.root} />
      <primitive object={effects.group} />
      <ErrorBoundary fallback={null} onError={onArmourModelError}>
        <Suspense fallback={null}>
          <ArmouredModel onModel={handleModel} />
        </Suspense>
      </ErrorBoundary>
    </group>
  );
}
