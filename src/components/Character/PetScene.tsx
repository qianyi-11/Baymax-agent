import { useEffect, useRef, type Ref } from "react";
import { Canvas } from "@react-three/fiber";
import { NeutralToneMapping } from "three";
import type { PointerLike } from "../../hooks/usePetPointer";
import { CAMERA_FOV, CAMERA_POSITION, VIEW } from "../../three/camera";
import type { ArmourState } from "../../three/transformations/ArmourController";
import { BaymaxCharacter, type CharacterHandle } from "./BaymaxCharacter";
import { CameraRig, FrameLimiter, GroundShadow, StudioLighting } from "./SceneParts";

interface PetSceneProps {
  characterRef: Ref<CharacterHandle>;
  /** Frames per second to draw at. */
  fps: number;
  onPointerDown: (event: PointerLike) => void;
  onArmourStateChange: (state: ArmourState) => void;
  /** Called if the armoured GLB cannot be loaded; the round body still shows. */
  onArmourModelError: (error: unknown) => void;
  /** Called if the graphics context is lost after start-up. */
  onContextLost: () => void;
}

/**
 * The transparent 3D view that holds the character.
 *
 * Throws (to the nearest ErrorBoundary) if WebGL cannot start.
 */
export function PetScene({
  characterRef,
  fps,
  onPointerDown,
  onArmourStateChange,
  onArmourModelError,
  onContextLost,
}: PetSceneProps) {
  // Removing the canvas also "loses" its context. That is expected, so only a
  // loss that happens while the scene is still on screen is reported.
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  return (
    <Canvas
      frameloop="demand"
      dpr={[1, 2]}
      gl={{ alpha: true, antialias: true, stencil: false, powerPreference: "default" }}
      camera={{ fov: CAMERA_FOV, near: VIEW.near, far: VIEW.far, position: CAMERA_POSITION }}
      onCreated={({ gl }) => {
        // Keeps the white body white and the armour colours true.
        gl.toneMapping = NeutralToneMapping;
        gl.setClearColor(0x000000, 0);
        gl.domElement.addEventListener("webglcontextlost", (event) => {
          event.preventDefault();
          if (alive.current) onContextLost();
        });
      }}
    >
      <FrameLimiter fps={fps} />
      <CameraRig />
      <StudioLighting />
      <GroundShadow />
      <BaymaxCharacter
        ref={characterRef}
        onPointerDown={onPointerDown}
        onArmourStateChange={onArmourStateChange}
        onArmourModelError={onArmourModelError}
      />
    </Canvas>
  );
}
