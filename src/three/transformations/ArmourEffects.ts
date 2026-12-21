import { AdditiveBlending, CanvasTexture, Color, Group, Sprite, SpriteMaterial, type Vector3 } from "three";

/**
 * Small glow flashes shown where an armour piece clamps on or lets go.
 *
 * Deliberately light: a fixed pool of sprites sharing one tiny texture, each
 * alive for a third of a second. Nothing is allocated after construction.
 */

const POOL_SIZE = 8;
const LIFETIME = 0.34;

interface Flash {
  sprite: Sprite;
  material: SpriteMaterial;
  age: number;
  size: number;
}

function createGlowTexture(): CanvasTexture {
  const size = 64;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (context) {
    const gradient = context.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
    gradient.addColorStop(0, "rgba(255, 255, 255, 1)");
    gradient.addColorStop(0.25, "rgba(255, 255, 255, 0.55)");
    gradient.addColorStop(1, "rgba(255, 255, 255, 0)");
    context.fillStyle = gradient;
    context.fillRect(0, 0, size, size);
  }
  return new CanvasTexture(canvas);
}

export class ArmourEffects {
  /** Add this to the scene. */
  readonly group = new Group();
  /** Set false to skip all flashes (user setting). */
  enabled = true;

  private readonly texture = createGlowTexture();
  private readonly flashes: Flash[] = [];
  private next = 0;

  constructor() {
    this.group.name = "ArmourEffects";
    for (let i = 0; i < POOL_SIZE; i++) {
      const material = new SpriteMaterial({
        map: this.texture,
        blending: AdditiveBlending,
        transparent: true,
        depthWrite: false,
        depthTest: false,
        toneMapped: false,
        opacity: 0,
      });
      const sprite = new Sprite(material);
      sprite.visible = false;
      sprite.raycast = () => {};
      sprite.renderOrder = 10;
      this.group.add(sprite);
      this.flashes.push({ sprite, material, age: LIFETIME, size: 0 });
    }
  }

  /** Shows one flash at a world position. `size` is in model units. */
  burst(position: Vector3, size: number, color: Color): void {
    if (!this.enabled) return;
    const flash = this.flashes[this.next];
    this.next = (this.next + 1) % POOL_SIZE;
    flash.age = 0;
    flash.size = size;
    flash.material.color.copy(color);
    flash.sprite.position.copy(position);
    flash.sprite.visible = true;
  }

  update(delta: number): void {
    for (const flash of this.flashes) {
      if (flash.age >= LIFETIME) continue;
      flash.age += delta;
      if (flash.age >= LIFETIME) {
        flash.sprite.visible = false;
        flash.material.opacity = 0;
        continue;
      }
      const progress = flash.age / LIFETIME;
      const scale = flash.size * (0.45 + 1.25 * progress);
      flash.sprite.scale.set(scale, scale, 1);
      flash.material.opacity = (1 - progress) ** 2;
    }
  }

  dispose(): void {
    this.texture.dispose();
    for (const flash of this.flashes) flash.material.dispose();
  }
}

/** Warm spark for a piece clamping on, cooler puff for one letting go. */
export const ATTACH_COLOR = new Color(1, 0.86, 0.6);
export const DETACH_COLOR = new Color(0.6, 0.8, 1);
