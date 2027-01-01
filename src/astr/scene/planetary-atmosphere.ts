import * as THREE from "three";
import { MeshBasicNodeMaterial } from "three/webgpu";
import { abs, cameraPosition, color, dot, float, max, normalWorld, normalize, pow, uniform } from "three/tsl";
import type { OrbitalBody } from "../../physics";

interface AtmosphereProfile {
  color: number;
  shell: number;
  limb: number;
  day: number;
  saturation: number;
  maxOpacity: number;
}

const PROFILES: Readonly<Record<string, AtmosphereProfile>> = Object.freeze({
  earth:   { color: 0x63b9ff, shell: 1.009, limb: 0.62, day: 0.055, saturation: 1.12, maxOpacity: 0.68 },
  venus:   { color: 0xf0bd79, shell: 1.022, limb: 0.48, day: 0.12, saturation: 1.06, maxOpacity: 0.58 },
  mars:    { color: 0xe59a68, shell: 1.012, limb: 0.34, day: 0.035, saturation: 1.08, maxOpacity: 0.42 },
  jupiter: { color: 0xe7c49b, shell: 1.035, limb: 0.36, day: 0.11, saturation: 1.045, maxOpacity: 0.48 },
  saturn:  { color: 0xe8d0a2, shell: 1.035, limb: 0.34, day: 0.10, saturation: 1.045, maxOpacity: 0.46 },
  uranus:  { color: 0x83d6e8, shell: 1.026, limb: 0.42, day: 0.09, saturation: 1.05, maxOpacity: 0.52 },
  neptune: { color: 0x4789ee, shell: 1.026, limb: 0.48, day: 0.095, saturation: 1.07, maxOpacity: 0.58 },
  titan:   { color: 0xd99450, shell: 1.018, limb: 0.52, day: 0.16, saturation: 1.12, maxOpacity: 0.62 }
});

interface AtmosphereUniforms {
  sunDirection: ReturnType<typeof uniform<THREE.Vector3>>;
}

/** Atmosphere is a separate view-dependent scattering shell, never part of the surface texture. */
export function createPlanetAtmosphere(body: OrbitalBody, radiusScale = 1): THREE.Mesh | null {
  const profile = PROFILES[body.id.toLowerCase()];
  if (!profile) return null;

  const sunDirection = uniform(new THREE.Vector3(1, 0, 0));
  const viewDirection = normalize(cameraPosition.sub(THREE.NodeMaterials ? new THREE.Vector3() : new THREE.Vector3()));
  // World-space Fresnel makes the shell strongest at the planetary limb.
  const viewVector = normalize(cameraPosition.sub(THREE.positionWorld));
  const fresnel = pow(float(1).sub(abs(dot(THREE.normalWorld, viewVector))), 2.6);
  const daylight = max(dot(THREE.normalWorld, sunDirection), 0);
  const scattering = fresnel.mul(profile.limb).add(pow(daylight, 0.72).mul(profile.day));
  const material = new MeshBasicNodeMaterial();
  material.colorNode = color(profile.color);
  material.opacityNode = scattering.clamp(0, profile.maxOpacity);
  material.transparent = true;
  material.depthWrite = false;
  material.depthTest = true;
  material.side = THREE.FrontSide;
  material.toneMapped = false;
  material.name = `AstralAtmosphere:${body.id}`;

  const geometry = new THREE.SphereGeometry(radiusScale * profile.shell, 96, 64);
  const shell = new THREE.Mesh(geometry, material);
  shell.name = `AtmosphereShell:${body.id}`;
  shell.renderOrder = 4;
  shell.frustumCulled = false;
  shell.userData.atmosphereUniforms = { sunDirection } satisfies AtmosphereUniforms;
  shell.userData.atmosphereProfile = body.id.toLowerCase();
  return shell;
}

export function updatePlanetAtmosphere(mesh: THREE.Mesh, sunPosition: THREE.Vector3): void {
  const uniforms = mesh.userData.atmosphereUniforms as AtmosphereUniforms | undefined;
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
