import * as THREE from "three";
import { MeshStandardNodeMaterial } from "three/webgpu";
import { abs, cameraPosition, color, dot, float, max, mix, normalWorld, normalize, positionWorld, pow, smoothstep, uniform } from "three/tsl";
import type { OrbitalBody } from "../../physics";

interface AtmosphereProfile {
  color: number;
  twilightColor: number;
  shell: number;
  limb: number;
  day: number;
  saturation: number;
  maxOpacity: number;
}

const PROFILES: Readonly<Record<string, AtmosphereProfile>> = Object.freeze({
  earth:   { color: 0x63b9ff, twilightColor: 0x9bcfff, shell: 1.045, limb: 0.62, day: 0.055, saturation: 1.12, maxOpacity: 0.68 },
  venus:   { color: 0xf0bd79, twilightColor: 0xffd29b, shell: 1.060, limb: 0.48, day: 0.12, saturation: 1.06, maxOpacity: 0.58 },
  mars:    { color: 0xe59a68, twilightColor: 0xffad79, shell: 1.035, limb: 0.34, day: 0.035, saturation: 1.08, maxOpacity: 0.42 },
  jupiter: { color: 0xe7c49b, twilightColor: 0xf4d4ad, shell: 1.065, limb: 0.36, day: 0.11, saturation: 1.045, maxOpacity: 0.48 },
  saturn:  { color: 0xe8d0a2, twilightColor: 0xf5dcb3, shell: 1.065, limb: 0.34, day: 0.10, saturation: 1.045, maxOpacity: 0.46 },
  uranus:  { color: 0x83d6e8, twilightColor: 0xa8e8ee, shell: 1.055, limb: 0.42, day: 0.09, saturation: 1.05, maxOpacity: 0.52 },
  neptune: { color: 0x4789ee, twilightColor: 0x83b5ff, shell: 1.055, limb: 0.48, day: 0.095, saturation: 1.07, maxOpacity: 0.58 },
  titan:   { color: 0xd99450, twilightColor: 0xf2b56e, shell: 1.050, limb: 0.52, day: 0.16, saturation: 1.12, maxOpacity: 0.62 }
});

interface AtmosphereUniforms {
  sunDirection: { value: THREE.Vector3 };
}

const LAYER_RADII = [0.18, 0.32, 0.47, 0.62, 0.76, 0.88, 1.0] as const;
const LAYER_DENSITY = [0.28, 0.24, 0.19, 0.14, 0.09, 0.045, 0.018] as const;

/**
 * Builds a set of tightly spaced scattering shells. Their decreasing density
 * approximates a continuous atmospheric falloff instead of a single hard rim.
 */
export function createPlanetAtmosphere(body: OrbitalBody, radiusScale = 1): THREE.Mesh | null {
  const profile = PROFILES[body.id.toLowerCase()];
  if (!profile) return null;

  const sunDirection = uniform(new THREE.Vector3(1, 0, 0));
  const viewVector = normalize(cameraPosition.sub(positionWorld));
  const viewSunDot = dot(viewVector, sunDirection);
  const normalSunDot = dot(normalWorld, sunDirection);
  const daylight = smoothstep(float(-0.16), float(0.30), normalSunDot);
  const twilight = smoothstep(float(-0.24), float(-0.02), normalSunDot)
    .mul(float(1).sub(smoothstep(float(0.02), float(0.27), normalSunDot)));
  const fresnel = pow(float(1).sub(abs(dot(normalWorld, viewVector))), 1.75);
  const backScatter = pow(max(float(0).sub(viewSunDot), 0), 5.5).mul(fresnel);
  // Rayleigh's broad symmetric lobe and a restrained forward Mie lobe add
  // physically legible day-side glow without changing the established star lighting.
  const rayleighPhase = float(0.75).mul(float(1).add(pow(viewSunDot, 2)));
  const miePhase = pow(max(float(0.015), float(1).add(viewSunDot.mul(0.82))), 4.0);
  const opticalDepth = pow(float(1).sub(normalSunDot.mul(0.5).add(0.5).clamp(0, 1)), 1.35);

  const nightColor = color(profile.color).mul(0.16);
  const dayColor = color(profile.color);
  const twilightColor = color(profile.twilightColor);
  const atmosphericTint = mix(nightColor, dayColor, daylight)
    .add(twilightColor.mul(twilight).mul(0.24));

  const geometry = new THREE.SphereGeometry(1, 96, 64);
  let innerShell: THREE.Mesh | null = null;

  for (let i = 0; i < LAYER_RADII.length; i++) {
    const radius = radiusScale * (1 + (profile.shell - 1) * LAYER_RADII[i]);
    const density = LAYER_DENSITY[i];
    const material = new MeshStandardNodeMaterial();
    material.colorNode = atmosphericTint;
    material.emissiveNode = color(profile.color).mul(
      fresnel.mul(0.07 * density).add(backScatter.mul(0.24 * density)).add(rayleighPhase.mul(opticalDepth).mul(0.055 * density)).add(miePhase.mul(fresnel).mul(0.035 * density)).add(twilight.mul(0.045 * density))
    );
    material.opacityNode = fresnel.mul(profile.limb * density)
      .add(pow(max(normalSunDot, 0), 0.72).mul(profile.day * density))
      .add(backScatter.mul(0.18 * density))
      .add(rayleighPhase.mul(opticalDepth).mul(0.075 * density))
      .add(miePhase.mul(fresnel).mul(0.055 * density))
      .add(twilight.mul(0.04 * density))
      .clamp(0, profile.maxOpacity * density);
    material.roughness = 1;
    material.metalness = 0;
    material.transparent = true;
    material.depthWrite = false;
    material.depthTest = true;
    material.side = THREE.FrontSide;
    material.toneMapped = false;
    material.name = `AstralAtmosphere:${body.id}:layer-${i}`;

    const layer = new THREE.Mesh(geometry, material);
    layer.scale.setScalar(innerShell ? radius / (radiusScale * (1 + (profile.shell - 1) * LAYER_RADII[0])) : radius);
    layer.name = `AtmosphereLayer:${body.id}:${i}`;
    layer.renderOrder = 4 + i;
    layer.frustumCulled = false;
    layer.userData.atmosphereLayer = i;

    if (!innerShell) innerShell = layer;
    else innerShell.add(layer);
  }

  if (!innerShell) return null;
  innerShell.name = `AtmosphereShell:${body.id}`;
  innerShell.userData.atmosphereUniforms = { sunDirection } satisfies AtmosphereUniforms;
  innerShell.userData.atmosphereProfile = body.id.toLowerCase();
  return innerShell;
}

export function updatePlanetAtmosphere(mesh: THREE.Mesh, sunPosition: THREE.Vector3): void {
  const shell = mesh.userData.atmosphereShell as THREE.Mesh | undefined;
  const uniforms = shell?.userData.atmosphereUniforms as AtmosphereUniforms | undefined;
  if (!uniforms) return;
  mesh.getWorldPosition(_atmosphereWorldPosition);
  uniforms.sunDirection.value.copy(sunPosition).sub(_atmosphereWorldPosition).normalize();
}

const _atmosphereWorldPosition = new THREE.Vector3();

/** Applies a restrained atmosphere-driven saturation lift to high-resolution albedo pixels. */
export function applyAtmosphericAlbedo(colorRgb: readonly [number, number, number], bodyId: string): [number, number, number] {
  const profile = PROFILES[bodyId.toLowerCase()];
  if (!profile || profile.saturation === 1) return [colorRgb[0], colorRgb[1], colorRgb[2]];
  const luminance = colorRgb[0] * 0.2126 + colorRgb[1] * 0.7152 + colorRgb[2] * 0.0722;
  return [
    THREE.MathUtils.clamp(luminance + (colorRgb[0] - luminance) * profile.saturation, 0, 1),
    THREE.MathUtils.clamp(luminance + (colorRgb[1] - luminance) * profile.saturation, 0, 1),
    THREE.MathUtils.clamp(luminance + (colorRgb[2] - luminance) * profile.saturation, 0, 1)
  ];
}

export function hasAtmosphere(bodyId: string): boolean {
  return Object.hasOwn(PROFILES, bodyId.toLowerCase());
}

export function atmosphereProfileForTests(bodyId: string): Readonly<AtmosphereProfile> | null {
  return PROFILES[bodyId.toLowerCase()] ?? null;
}
