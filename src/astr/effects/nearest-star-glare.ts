import * as THREE from "three";

export interface LuminousBody {
  position: THREE.Vector3;
  radius: number;
  luminosity?: number;
}

function createGlowTexture(): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 256;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("ASTR could not create the star-glare texture.");
  const gradient = context.createRadialGradient(128, 128, 2, 128, 128, 126);
  gradient.addColorStop(0, "rgba(255,255,245,1)");
  gradient.addColorStop(0.035, "rgba(255,246,220,0.92)");
  gradient.addColorStop(0.12, "rgba(255,210,150,0.42)");
  gradient.addColorStop(0.32, "rgba(255,166,92,0.13)");
  gradient.addColorStop(0.62, "rgba(255,145,80,0.035)");
  gradient.addColorStop(1, "rgba(255,130,70,0)");
  context.fillStyle = gradient;
  context.fillRect(0, 0, 256, 256);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

/** A camera-facing, soft optical halo driven by the nearest registered luminous body. */
export class NearestStarGlare {
  readonly sprite: THREE.Sprite;
  private readonly material: THREE.SpriteMaterial;

  constructor() {
    this.material = new THREE.SpriteMaterial({
      map: createGlowTexture(),
      color: 0xffffff,
      transparent: true,
      opacity: 0,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
      depthTest: true,
      toneMapped: false,
    });
    this.sprite = new THREE.Sprite(this.material);
    this.sprite.name = "ASTR.NearestStarGlare";
    this.sprite.renderOrder = 5;
    this.sprite.visible = false;
  }

  update(camera: THREE.PerspectiveCamera, stars: readonly LuminousBody[], viewportHeight: number): void {
    if (stars.length === 0 || viewportHeight <= 0) {
      this.sprite.visible = false;
      return;
    }

    const cameraDirection = camera.getWorldDirection(new THREE.Vector3());
    const cameraPosition = camera.getWorldPosition(new THREE.Vector3());
    let nearest: LuminousBody | undefined;
    let nearestDistance = Number.POSITIVE_INFINITY;
    let nearestAlignment = -1;

    for (const star of stars) {
      const offset = star.position.clone().sub(cameraPosition);
      const distance = offset.length();
      if (distance <= 0) continue;
      const alignment = offset.normalize().dot(cameraDirection);
      if (alignment > 0 && distance < nearestDistance) {
        nearest = star;
        nearestDistance = distance;
        nearestAlignment = alignment;
      }
    }

    if (!nearest) {
      this.sprite.visible = false;
      return;
    }

    const towardCamera = cameraPosition.sub(nearest.position).normalize();
    this.sprite.position.copy(nearest.position).addScaledVector(towardCamera, nearest.radius * 1.15);
    const worldHeight = 2 * nearestDistance * Math.tan(THREE.MathUtils.degToRad(camera.fov * 0.5));
    const haloWorldSize = worldHeight * (112 / viewportHeight);
    const physicalDiscSize = nearest.radius * 3.2;
    const luminosity = Math.max(0.01, nearest.luminosity ?? 1);
    const distanceAttenuation = luminosity / (luminosity + nearestDistance * nearestDistance * 0.08);
    this.sprite.scale.setScalar(Math.max(haloWorldSize, physicalDiscSize));
    this.material.opacity = THREE.MathUtils.clamp((0.12 + distanceAttenuation * 0.48) * nearestAlignment, 0, 0.62);
    this.sprite.visible = true;
  }

  dispose(): void {
    this.material.map?.dispose();
    this.material.dispose();
  }
}
