import * as THREE from "three";

export interface LuminousBody {
  position: THREE.Vector3;
  radius: number;
  luminosity?: number;
}

interface FlareLayer {
  sprite: THREE.Sprite;
  material: THREE.SpriteMaterial;
  pixels: number;
  opacity: number;
  phase: number;
}

function radialTexture(size: number, stops: readonly [number, string][]): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("ASTR could not create a sunflare texture.");
  const gradient = context.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
  for (const [offset, color] of stops) gradient.addColorStop(offset, color);
  context.fillStyle = gradient;
  context.fillRect(0, 0, size, size);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

function makeHaloTexture(): THREE.CanvasTexture {
  return radialTexture(512, [
    [0, "rgba(255,255,248,1)"], [0.025, "rgba(255,249,228,.98)"],
    [0.07, "rgba(255,224,174,.72)"], [0.18, "rgba(255,177,105,.30)"],
    [0.38, "rgba(255,142,82,.10)"], [0.7, "rgba(255,124,72,.025)"],
    [1, "rgba(255,110,60,0)"],
  ]);
}

function makeDiffractionTexture(): THREE.CanvasTexture {
  const size = 512, center = size / 2;
  const canvas = document.createElement("canvas");
  canvas.width = size; canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("ASTR could not create the diffraction texture.");
  const glow = context.createRadialGradient(center, center, 0, center, center, center);
  glow.addColorStop(0, "rgba(255,255,240,.72)");
  glow.addColorStop(.025, "rgba(255,239,205,.3)");
  glow.addColorStop(.18, "rgba(255,190,130,.08)");
  glow.addColorStop(1, "rgba(255,160,100,0)");
  context.fillStyle = glow; context.fillRect(0, 0, size, size);
  context.save(); context.translate(center, center);
  for (let i = 0; i < 4; i++) {
    context.rotate(Math.PI / 2);
    const ray = context.createLinearGradient(0, 0, 0, center * 0.72);
    ray.addColorStop(0, "rgba(255,255,245,.42)");
    ray.addColorStop(.06, "rgba(255,244,220,.16)");
    ray.addColorStop(.34, "rgba(255,210,160,.025)");
    ray.addColorStop(1, "rgba(255,190,140,0)");
    context.fillStyle = ray; context.beginPath();
    context.moveTo(-1.1, 0); context.lineTo(-.35, -center * 0.72);
    context.lineTo(.35, -center * 0.72); context.lineTo(1.1, 0);
    context.closePath(); context.fill();
  }
  context.restore();
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

function makeLensRingTexture(): THREE.CanvasTexture {
  const size = 512, center = size / 2;
  const canvas = document.createElement("canvas");
  canvas.width = size; canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("ASTR could not create the lens-ring texture.");
  const glow = context.createRadialGradient(center, center, 90, center, center, 238);
  glow.addColorStop(0, "rgba(255,210,160,0)");
  glow.addColorStop(.72, "rgba(255,190,135,.015)");
  glow.addColorStop(.9, "rgba(255,205,160,.16)");
  glow.addColorStop(1, "rgba(255,170,115,0)");
  context.fillStyle = glow; context.fillRect(0, 0, size, size);
  context.strokeStyle = "rgba(255,222,180,.15)"; context.lineWidth = 2;
  context.beginPath(); context.arc(center, center, 190, 0, Math.PI * 2); context.stroke();
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

function makeGhostTexture(): THREE.CanvasTexture {
  return radialTexture(256, [
    [0, "rgba(190,225,255,.30)"], [.12, "rgba(155,205,255,.16)"],
    [.45, "rgba(120,175,255,.045)"], [.82, "rgba(130,175,255,.012)"],
    [1, "rgba(120,160,255,0)"],
  ]);
}

/**
 * Scale the flare by the star's apparent angular radius.
 * The reference is the same star viewed from 1 AU; the viewport cap prevents
 * close-up views from letting the optical effect overwhelm the scene.
 */
export function apparentFlareScale(radius: number, distance: number, viewportHeight: number): number {
  if (!(radius > 0) || !(distance > 0) || !(viewportHeight > 0)) return 0.06;
  const referenceAngularRadius = Math.atan(radius);
  const apparentAngularRadius = Math.atan(radius / distance);
  const distanceScale = apparentAngularRadius / referenceAngularRadius;
  const viewportLimit = Math.max(1, viewportHeight * 0.68 / 360);
  return THREE.MathUtils.clamp(distanceScale, 0.06, Math.min(3.5, viewportLimit));
}

/** Multi-element optical sunflare with manually evaluated celestial-body occlusion. */
export class NearestStarGlare {
  readonly sprite = new THREE.Group();
  private readonly layers: FlareLayer[] = [];
  private readonly ghosts: FlareLayer[] = [];
  private readonly raycaster = new THREE.Raycaster();
  private readonly cameraPosition = new THREE.Vector3();
  private readonly cameraDirection = new THREE.Vector3();
  private readonly projected = new THREE.Vector3();

  constructor() {
    this.sprite.name = "ASTR.NearestStarSunflare";
    // Compact solar corona: a tight photospheric glow and faint four-point diffraction.
    this.addLayer(makeHaloTexture(), 68, 0.22, false, 0.2);
    this.addLayer(makeDiffractionTexture(), 104, 0.045, false, 0);
    for (const [pixels, opacity, phase] of [[34, 0.025, 0.4], [24, 0.015, 1.2]] as const) {
      this.addLayer(makeGhostTexture(), pixels, opacity, true, phase);
    }
    this.sprite.visible = false;
  }

  private addLayer(texture: THREE.Texture, pixels: number, opacity: number, ghost = false, phase = 0): void {
    const material = new THREE.SpriteMaterial({
      map: texture, color: ghost ? 0xc9ddff : 0xffffff, transparent: true, opacity: 0,
      blending: THREE.AdditiveBlending, depthWrite: false, depthTest: false, toneMapped: false,
    });
    const sprite = new THREE.Sprite(material);
    sprite.renderOrder = 20; sprite.scale.setScalar(1); this.sprite.add(sprite);
    const layer = { sprite, material, pixels, opacity, phase };
    (ghost ? this.ghosts : this.layers).push(layer);
  }

  update(
    camera: THREE.PerspectiveCamera,
    stars: readonly LuminousBody[],
    viewportHeight: number,
    occluders: readonly THREE.Object3D[] = [],
    timeSeconds = 0,
  ): void {
    this.sprite.visible = false;
    if (stars.length === 0 || viewportHeight <= 0) return;
    camera.getWorldPosition(this.cameraPosition);
    camera.getWorldDirection(this.cameraDirection);
    let nearest: LuminousBody | undefined;
    let nearestDistance = Number.POSITIVE_INFINITY;
    let nearestAlignment = -1;
    for (const star of stars) {
      const offset = star.position.clone().sub(this.cameraPosition);
      const distance = offset.length();
      if (distance <= star.radius || distance <= 0) continue;
      const alignment = offset.normalize().dot(this.cameraDirection);
      if (alignment > 0 && distance < nearestDistance) {
        nearest = star; nearestDistance = distance; nearestAlignment = alignment;
      }
    }
    if (!nearest) return;
    this.raycaster.set(this.cameraPosition, nearest.position.clone().sub(this.cameraPosition).normalize());
    this.raycaster.near = camera.near;
    this.raycaster.far = Math.max(camera.near, nearestDistance - nearest.radius * 0.08);
    if (occluders.length && this.raycaster.intersectObjects([...occluders], true).length > 0) return;
    this.projected.copy(nearest.position).project(camera);
    if (Math.abs(this.projected.x) >= 1.35 || Math.abs(this.projected.y) >= 1.35) return;

    const towardCamera = this.cameraPosition.clone().sub(nearest.position).normalize();
    const flareCenter = nearest.position.clone().addScaledVector(towardCamera, nearest.radius * 1.25);
    const worldHeight = 2 * nearestDistance * Math.tan(THREE.MathUtils.degToRad(camera.fov * 0.5));
    const worldPerPixel = worldHeight / viewportHeight;
    // Keep the flare tied to the star's apparent angular size: zooming toward
    // the star enlarges every optical layer, while moving away shrinks it.
    const apparentScale = apparentFlareScale(nearest.radius, nearestDistance, viewportHeight);
    const apparentFlux = Math.max(0, nearest.luminosity ?? 1) / Math.max(nearestDistance * nearestDistance, nearest.radius * nearest.radius);
    const brightness = THREE.MathUtils.clamp(Math.sqrt(apparentFlux / (apparentFlux + 0.0015)), 0, 1);
    const alignmentFade = THREE.MathUtils.smoothstep(nearestAlignment, 0.5, 0.96);
    const strength = brightness * alignmentFade;
    this.sprite.position.copy(flareCenter);
    for (let i = 0; i < this.layers.length; i++) {
      const layer = this.layers[i];
      layer.sprite.position.set(0, 0, 0);
      const pulse = 1 + 0.012 * Math.sin(timeSeconds * 0.73 + layer.phase)
        + 0.006 * Math.sin(timeSeconds * 1.91 + layer.phase * 2.3);
      layer.sprite.scale.setScalar(worldPerPixel * layer.pixels * apparentScale * pulse);
      layer.material.rotation = i === 1
        ? 0.08 + timeSeconds * 0.018
        : i === 2 ? Math.sin(timeSeconds * 0.11) * 0.035 : 0;
      layer.material.opacity = layer.opacity * strength * pulse;
    }
    const ghostFactors = [-0.28, 0.38];
    for (let i = 0; i < this.ghosts.length; i++) {
      const layer = this.ghosts[i], factor = ghostFactors[i];
      const ghostWorld = new THREE.Vector3(
        -this.projected.x * factor, -this.projected.y * factor, this.projected.z,
      ).unproject(camera);
      layer.sprite.position.copy(ghostWorld).sub(this.sprite.position);
      const shimmer = 0.9 + 0.1 * Math.sin(timeSeconds * 0.48 + layer.phase);
      layer.sprite.scale.setScalar(worldPerPixel * layer.pixels * apparentScale * shimmer);
      layer.material.opacity = layer.opacity * strength * shimmer;
    }
    this.sprite.visible = strength > 0.001;
  }

  dispose(): void {
    for (const layer of [...this.layers, ...this.ghosts]) {
      layer.material.map?.dispose(); layer.material.dispose();
    }
    this.sprite.clear();
  }
}
