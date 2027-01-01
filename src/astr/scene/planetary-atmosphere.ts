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
  earth:   { color: 0x63b9ff, twilightColor: 0x9bcfff, shell: 1.009, limb: 0.62, day: 0.055, saturation: 1.12, maxOpacity: 0.68 },
  venus:   { color: 0xf0bd79, twilightColor: 0xffd29b, shell: 1.022, limb: 0.48, day: 0.12, saturation: 1.06, maxOpacity: 0.58 },
  mars:    { color: 0xe59a68, twilightColor: 0xffad79, shell: 1.012, limb: 0.34, day: 0.035, saturation: 1.08, maxOpacity: 0.42 },
  jupiter: { color: 0xe7c49b, twilightColor: 0xf4d4ad, shell: 1.035, limb: 0.36, day: 0.11, saturation: 1.045, maxOpacity: 0.48 },
  saturn:  { color: 0xe8d0a2, twilightColor: 0xf5dcb3, shell: 1.035, limb: 0.34, day: 0.10, saturation: 1.045, maxOpacity: 0.46 },
  uranus:  { color: 0x83d6e8, twilightColor: 0xa8e8ee, shell: 1.026, limb: 0.42, day: 0.09, saturation: 1.05, maxOpacity: 0.52 },
  neptune: { color: 0x4789ee, twilightColor: 0x83b5ff, shell: 1.026, limb: 0.48, day: 0.095, saturation: 1.07, maxOpacity: 0.58 },
  titan:   { color: 0xd99450, twilightColor: 0xf2b56e, shell: 1.018, limb: 0.52, day: 0.16, saturation: 1.12, maxOpacity: 0.62 }
});

interface AtmosphereUniforms {
  sunDirection: { value: THREE.Vector3 };
}

/** A separately lit atmospheric shell with limb, twilight and back-scattering effects. */
export function createPlanetAtmosphere(body: OrbitalBody, radiusScale = 1): THREE.Mesh | null {
  const profile = PROFILES[body.id.toLowerCase()];
  if (!profile) return null;

  const sunDirection = uniform(new THREE.Vector3(1, 0, 0));
  const viewVector = normalize(cameraPosition.sub(positionWorld));
  const viewSunDot = dot(viewVector, sunDirection);
  const normalSunDot = dot(normalWorld, sunDirection);

  // Smooth day/night transition avoids a hard terminator across the atmospheric shell.
  const daylight = smoothstep(float(-0.12), float(0.28), normalSunDot);
  const twilight = smoothstep(float(-0.20), float(-0.015), normalSunDot)
    .mul(float(1).sub(smoothstep(float(0.015), float(0.24), normalSunDot)));

  // Fresnel creates the thin blue limb. Back-scattering brightens the rim when
  // the star is behind the atmosphere from the camera's point of view.
  const fresnel = pow(float(1).sub(abs(dot(normalWorld, viewVector))), 2.6);
  const backScatter = pow(max(float(0).sub(viewSunDot), 0), 7.0).mul(fresnel);

  const nightColor = color(profile.color).mul(0.22);
  const dayColor = color(profile.color);
  const twilightColor = color(profile.twilightColor);
  const atmosphericTint = mix(nightColor, dayColor, daylight)
    .add(twilightColor.mul(twilight).mul(0.28));

  const material = new MeshStandardNodeMaterial();
  material.colorNode = atmosphericTint;
  material.emissiveNode = color(profile.color).mul(
    fresnel.mul(0.10).add(backScatter.mul(0.34)).add(twilight.mul(0.06))
  );
  material.opacityNode = fresnel.mul(profile.limb)
    .add(pow(max(normalSunDot, 0), 0.72).mul(profile.day))
    .add(backScatter.mul(0.24))
    .add(twilight.mul(0.045))
    .clamp(0, profile.maxOpacity);
  material.roughness = 1;
  material.metalness = 0;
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
