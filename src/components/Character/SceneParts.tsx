import { useEffect, useLayoutEffect, useMemo } from "react";
import { useThree } from "@react-three/fiber";
import { CanvasTexture, PMREMGenerator, type PerspectiveCamera, SRGBColorSpace } from "three";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { CAMERA_FOV, CAMERA_POSITION, CAMERA_TARGET, VIEW } from "../../three/camera";

/**
 * Redraws the scene at a capped rate.
 *
 * The canvas runs in "demand" mode, so nothing is rendered unless asked.
 * requestAnimationFrame stops by itself while the window is hidden, which
 * means a hidden pet costs no GPU time at all.
 */
export function FrameLimiter({ fps }: { fps: number }) {
  const invalidate = useThree((state) => state.invalidate);

  useEffect(() => {
    const interval = 1000 / fps;
    let handle = 0;
    let last = 0;

    const tick = (now: number) => {
      handle = requestAnimationFrame(tick);
      // 1 ms of slack so a 60 Hz display does not skip every other target frame.
      if (now - last >= interval - 1) {
        last = now;
        invalidate();
      }
    };

    handle = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(handle);
  }, [fps, invalidate]);

  return null;
}

/** Points the fixed camera at the middle of the character (see three/camera.ts). */
export function CameraRig() {
  const camera = useThree((state) => state.camera) as PerspectiveCamera;
  const invalidate = useThree((state) => state.invalidate);

  useLayoutEffect(() => {
    camera.fov = CAMERA_FOV;
    camera.near = VIEW.near;
    camera.far = VIEW.far;
    camera.position.set(...CAMERA_POSITION);
    camera.lookAt(...CAMERA_TARGET);
    camera.updateProjectionMatrix();
    invalidate();
  }, [camera, invalidate]);

  return null;
}

/**
 * Soft studio lighting.
 *
 * A generated "room" environment gives the white body gentle shading and
 * gives the metallic armour something to reflect — no image files or network
 * access needed. One directional light adds shape from the upper left.
 */
export function StudioLighting() {
  const gl = useThree((state) => state.gl);
  const scene = useThree((state) => state.scene);

  useEffect(() => {
    const generator = new PMREMGenerator(gl);
    const room = new RoomEnvironment();
    const target = generator.fromScene(room, 0.04);

    scene.environment = target.texture;
    scene.environmentIntensity = 0.5;

    return () => {
      scene.environment = null;
      target.dispose();
      room.dispose();
      generator.dispose();
    };
  }, [gl, scene]);

  return (
    <>
      <directionalLight position={[-1.8, 2.8, 2.0]} intensity={1.35} />
      <directionalLight position={[2, 0.8, -1.5]} intensity={0.3} />
    </>
  );
}

/** A soft blob under the feet so the character reads as standing on the desktop. */
export function GroundShadow() {
  const texture = useMemo(() => {
    const size = 128;
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const context = canvas.getContext("2d");
    if (context) {
      const gradient = context.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
      gradient.addColorStop(0, "rgba(0, 0, 0, 0.55)");
      gradient.addColorStop(0.55, "rgba(0, 0, 0, 0.22)");
      gradient.addColorStop(1, "rgba(0, 0, 0, 0)");
      context.fillStyle = gradient;
      context.fillRect(0, 0, size, size);
    }
    const result = new CanvasTexture(canvas);
    result.colorSpace = SRGBColorSpace;
    return result;
  }, []);

  useEffect(() => () => texture.dispose(), [texture]);

  return (
    <mesh rotation-x={-Math.PI / 2} position={[0, 0.002, 0.01]} scale={[0.78, 0.44, 1]} raycast={() => {}}>
      <planeGeometry />
      <meshBasicMaterial map={texture} transparent depthWrite={false} toneMapped={false} />
    </mesh>
  );
}
