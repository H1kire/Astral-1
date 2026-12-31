import * as THREE from "three";

export interface StarfieldOptions {
  count?: number;
  radius?: number;
  brightness?: number;
  seed?: number;
}

/** Camera-centred procedural background. It has no dependency on PSFE or body data. */
export function createStarfield(options: StarfieldOptions = {}): THREE.Points {
  const count = Math.max(0, Math.floor(options.count ?? 1800));
  const radius = Math.max(10, options.radius ?? 145);
  const brightness = THREE.MathUtils.clamp(options.brightness ?? 0.8, 0, 3);
  let state = (options.seed ?? 0x41535452) >>> 0;
  const random = (): number => {
    state = (1664525 * state + 1013904223) >>> 0;
    return state / 0x100000000;
  };
  const positions = new Float32Array(count * 3);
  const colors = new Float32Array(count * 3);
  const palette = [new THREE.Color("#b9d7ff"), new THREE.Color("#e5edff"), new THREE.Color("#fff0d2"), new THREE.Color("#ffffff")];
  for (let i = 0; i < count; i++) {
    const z = random() * 2 - 1;
    const azimuth = random() * Math.PI * 2;
    const radial = Math.sqrt(1 - z * z);
    const distance = radius * (0.72 + random() * 0.28);
    positions[i * 3] = Math.cos(azimuth) * radial * distance;
    positions[i * 3 + 1] = z * distance;
    positions[i * 3 + 2] = Math.sin(azimuth) * radial * distance;
    const color = palette[Math.floor(random() * palette.length)];
    const tint = (0.55 + random() * 0.45) * brightness;
    colors[i * 3] = color.r * tint;
    colors[i * 3 + 1] = color.g * tint;
    colors[i * 3 + 2] = color.b * tint;
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  const material = new THREE.PointsMaterial({ size: 0.32, sizeAttenuation: false, vertexColors: true, transparent: true, opacity: 0.9, depthWrite: false, blending: THREE.AdditiveBlending });
  const field = new THREE.Points(geometry, material);
  field.name = "ASTR.ProceduralStarfield";
  field.frustumCulled = false;
  field.renderOrder = -1000;
  return field;
}
