import * as THREE from "three";
import type { OrbitalBody } from "../../physics";

export type SurfaceFamily = "rocky" | "icy" | "oceanic" | "gas-giant" | "ice-giant";

export interface TextureGeneratorOptions {
  seed?: string;
  textureSize?: number;
  atmosphere?: boolean;
}

export interface GeneratedSurface {
  mesh: THREE.Mesh<THREE.SphereGeometry, THREE.MeshStandardMaterial>;
  atmosphere: THREE.Mesh<THREE.SphereGeometry, THREE.MeshBasicMaterial> | null;
  family: SurfaceFamily;
  /** The generated shell is a visual envelope only; it contains no crust or mantle data. */
  renderDomain: "surface-to-atmosphere-top";
}

const ROCKY_IDS = new Set(["mercury", "venus", "earth", "mars", "moon", "phobos", "deimos", "charon"]);
const ICE_IDS = new Set(["pluto", "europa", "ganymede", "callisto", "enceladus", "tethys", "dione", "rhea", "iapetus", "miranda", "ariel", "umbriel", "titania", "oberon", "triton", "nereid", "titan"]);
const OCEAN_IDS = new Set(["earth"]);
const GAS_IDS = new Set(["jupiter", "saturn"]);
const ICE_GIANT_IDS = new Set(["uranus", "neptune"]);
const ATMOSPHERE_IDS = new Set(["earth", "venus", "mars", "jupiter", "saturn", "uranus", "neptune", "titan"]);

function hashString(value: string): number {
  let hash = 2166136261;
  for (let i = 0; i < value.length; i++) {
    hash ^= value.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}

function hash3(x: number, y: number, z: number, seed: number): number {
  let h = Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263) + Math.imul(z | 0, 2147483647) + seed;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967295;
}

function smooth(t: number): number { return t * t * (3 - 2 * t); }

function noise3(x: number, y: number, z: number, seed: number): number {
  const ix = Math.floor(x), iy = Math.floor(y), iz = Math.floor(z);
  const fx = smooth(x - ix), fy = smooth(y - iy), fz = smooth(z - iz);
  const a = THREE.MathUtils.lerp(hash3(ix, iy, iz, seed), hash3(ix + 1, iy, iz, seed), fx);
  const b = THREE.MathUtils.lerp(hash3(ix, iy + 1, iz, seed), hash3(ix + 1, iy + 1, iz, seed), fx);
  const c = THREE.MathUtils.lerp(hash3(ix, iy, iz + 1, seed), hash3(ix + 1, iy, iz + 1, seed), fx);
  const d = THREE.MathUtils.lerp(hash3(ix, iy + 1, iz + 1, seed), hash3(ix + 1, iy + 1, iz + 1, seed), fx);
  return THREE.MathUtils.lerp(THREE.MathUtils.lerp(a, b, fy), THREE.MathUtils.lerp(c, d, fy), fz) * 2 - 1;
}

function fbm(x: number, y: number, z: number, seed: number, octaves = 5): number {
  let sum = 0, amplitude = 0.5, norm = 0, frequency = 1;
  for (let i = 0; i < octaves; i++) {
    sum += noise3(x * frequency, y * frequency, z * frequency, seed + i * 1013) * amplitude;
    norm += amplitude;
    amplitude *= 0.5;
    frequency *= 2.03;
  }
  return sum / norm;
}

export function classifySurface(body: Pick<OrbitalBody, "id" | "massKg" | "radiusM">): SurfaceFamily {
  const id = body.id.toLowerCase();
  if (GAS_IDS.has(id)) return "gas-giant";
  if (ICE_GIANT_IDS.has(id)) return "ice-giant";
  if (OCEAN_IDS.has(id)) return "oceanic";
  if (ICE_IDS.has(id)) return "icy";
  if (ROCKY_IDS.has(id)) return "rocky";
  // Density is calculated in kg/m³; thresholds below use the same SI unit.
  const densityKgM3 = body.massKg / Math.max(1, (4 / 3) * Math.PI * body.radiusM ** 3);
  if (body.massKg > 8e25) return densityKgM3 < 1_000 ? "gas-giant" : "ice-giant";
  if (body.massKg > 8e24 && densityKgM3 < 2_200) return "ice-giant";
  if (densityKgM3 < 1_800) return "icy";
  return "rocky";
}

const PALETTES: Record<SurfaceFamily, { low: THREE.Color; mid: THREE.Color; high: THREE.Color; ocean?: THREE.Color }> = {
  rocky: { low: new THREE.Color("#292b2d"), mid: new THREE.Color("#927b62"), high: new THREE.Color("#d2c8b5") },
  icy: { low: new THREE.Color("#35414a"), mid: new THREE.Color("#aabac4"), high: new THREE.Color("#f1f4f4") },
  oceanic: { low: new THREE.Color("#102d4a"), mid: new THREE.Color("#347a91"), high: new THREE.Color("#c8c5ad"), ocean: new THREE.Color("#123e69") },
  "gas-giant": { low: new THREE.Color("#765744"), mid: new THREE.Color("#c6a17e"), high: new THREE.Color("#ead8b6") },
  "ice-giant": { low: new THREE.Color("#285c78"), mid: new THREE.Color("#68b0c1"), high: new THREE.Color("#c4e2e4") }
};

function surfaceHeight(direction: THREE.Vector3, family: SurfaceFamily, seed: number): number {
  const broad = fbm(direction.x * 3.2, direction.y * 3.2, direction.z * 3.2, seed, 6);
  const detail = fbm(direction.x * 19, direction.y * 19, direction.z * 19, seed + 71, 4);
  const ridges = 1 - Math.abs(fbm(direction.x * 9, direction.y * 9, direction.z * 9, seed + 149, 4));
  const amplitude = family === "icy" ? 0.0032 : family === "oceanic" ? 0.0012 : 0.0022;
  return amplitude * (broad * 0.72 + detail * 0.18 + (ridges - 0.5) * 0.1);
}

function hash2(x: number, y: number, seed: number): number {
  let h = Math.imul(x | 0, 0x1f123bb5) ^ Math.imul(y | 0, 0x5f356495) ^ seed;
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967295;
}

function noise2D(u: number, v: number, seed: number, horizontalPeriod: number): number {
  const ix = Math.floor(u), iy = Math.floor(v);
  const fx = smooth(u - ix), fy = smooth(v - iy);
  const wrap = (x: number) => ((x % horizontalPeriod) + horizontalPeriod) % horizontalPeriod;
  const x0 = wrap(ix), x1 = wrap(ix + 1);
  const a = THREE.MathUtils.lerp(hash2(x0, iy, seed), hash2(x1, iy, seed), fx);
  const b = THREE.MathUtils.lerp(hash2(x0, iy + 1, seed), hash2(x1, iy + 1, seed), fx);
  return THREE.MathUtils.lerp(a, b, fy) * 2 - 1;
}

function makeSurfaceTexture(family: SurfaceFamily, seed: number, size: number): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = Math.max(2, Math.floor(size / 2));
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Canvas 2D context is unavailable for procedural surface generation.");
  const image = context.createImageData(canvas.width, canvas.height);
  const palette = PALETTES[family];
  const gas = family === "gas-giant" || family === "ice-giant";
  const low = palette.low, mid = palette.mid, high = palette.high;
  const ocean = palette.ocean;
  const height = canvas.height;
  for (let y = 0; y < height; y++) {
    const latitude = Math.PI * (0.5 - y / (height - 1));
    const sinLat = Math.sin(latitude);
    for (let x = 0; x < canvas.width; x++) {
      const u = x / canvas.width;
      const v = y / (height - 1);
      // Two seamless periodic noise octaves are enough for albedo breakup;
      // expensive 3D fractal noise is reserved for the much smaller vertex set.
      // Giant-planet cloud decks are zonal structures, not pixel-scale noise.
      // Keep only low-frequency turbulence so the atmosphere shell cannot read as speckling.
      const broad = gas
        ? noise2D(u * 3, v * 2, seed, 3)
        : noise2D(u * 8, v * 5, seed, 8);
      const detailScale = size / 512;
      const fine = gas ? 0 : noise2D(u * 32 * detailScale, v * 20 * detailScale, seed + 91, 32 * detailScale);
      let elevation = broad * 0.76 + fine * 0.24;
      if (gas) {
        const bandFrequency = family === "gas-giant" ? 31 : 17;
        const band = Math.sin(latitude * bandFrequency + broad * 0.38);
        elevation = band * 0.88 + broad * 0.12;
      }
      const t = THREE.MathUtils.clamp(0.5 + elevation * (gas ? 0.48 : 0.95), 0, 1);
      const blend = t < 0.5 ? t * 2 : (t - 0.5) * 2;
      let r = t < 0.5 ? low.r + (mid.r - low.r) * blend : mid.r + (high.r - mid.r) * blend;
      let g = t < 0.5 ? low.g + (mid.g - low.g) * blend : mid.g + (high.g - mid.g) * blend;
      let b = t < 0.5 ? low.b + (mid.b - low.b) * blend : mid.b + (high.b - mid.b) * blend;
      if (family === "oceanic" && ocean) {
        const land = smooth(THREE.MathUtils.clamp((elevation + 0.08) * 3.5, 0, 1));
        r = ocean.r + (r - ocean.r) * land;
        g = ocean.g + (g - ocean.g) * land;
        b = ocean.b + (b - ocean.b) * land;
      }
      if (family === "icy" || family === "ice-giant") {
        const polar = Math.pow(Math.abs(sinLat), 12) * 0.28;
        r += (high.r - r) * polar;
        g += (high.g - g) * polar;
        b += (high.b - b) * polar;
      }
      const index = (y * canvas.width + x) * 4;
      image.data[index] = Math.round(r * 255);
      image.data[index + 1] = Math.round(g * 255);
      image.data[index + 2] = Math.round(b * 255);
      image.data[index + 3] = 255;
    }
  }
  context.putImageData(image, 0, 0);
  const texture = new THREE.CanvasTexture(canvas);
  // Pixel bytes are written in linear RGB from Three.Color values.
  texture.colorSpace = THREE.LinearSRGBColorSpace;
  texture.wrapS = THREE.RepeatWrapping;
  texture.wrapT = THREE.ClampToEdgeWrapping;
  texture.anisotropy = 8;
  texture.generateMipmaps = true;
  texture.minFilter = THREE.LinearMipmapLinearFilter;
  texture.magFilter = THREE.LinearFilter;
  return texture;
}

function makeAtmosphere(radius: number, family: SurfaceFamily, bodyId: string): THREE.Mesh<THREE.SphereGeometry, THREE.MeshBasicMaterial> | null {
  const gasFamily = family === "gas-giant" || family === "ice-giant";
  if (!gasFamily && !ATMOSPHERE_IDS.has(bodyId.toLowerCase())) return null;
  const color = family === "gas-giant" ? new THREE.Color("#e8cda7")
    : family === "ice-giant" ? new THREE.Color("#78c6e2")
    : family === "rocky" ? new THREE.Color("#d39a72") : new THREE.Color("#5b9ed6");
  // WebGPURenderer does not support GLSL ShaderMaterial, including on its WebGL2 fallback.
  // A built-in material keeps the atmospheric limb compatible with both renderer backends.
  const material = new THREE.MeshBasicMaterial({
    color,
    transparent: true,
    opacity: family === "gas-giant" ? 0.12 : family === "ice-giant" ? 0.16 : 0.16,
    depthWrite: false,
    depthTest: true,
    side: THREE.BackSide,
    toneMapped: false,
  });
  const shell = new THREE.Mesh(new THREE.SphereGeometry(radius * 1.018, 64, 48), material);
  shell.renderOrder = 3;
  shell.frustumCulled = false;
  return shell;
}


/**
 * Builds a high-detail spherical albedo map. Sampling 3D noise on the unit sphere
 * avoids the stretched, rectangular and visibly tiled look of latitude/longitude noise.
 * Rows are yielded to the browser so a 2K bake does not monopolize one frame.
 */
async function makeDetailedSurfaceTexture(family: SurfaceFamily, seed: number, size: number): Promise<THREE.CanvasTexture> {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = Math.max(2, Math.floor(size / 2));
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Canvas 2D context is unavailable for detailed surface generation.");
  const image = context.createImageData(canvas.width, canvas.height);
  const palette = PALETTES[family];
  const gas = family === "gas-giant" || family === "ice-giant";
  const { low, mid, high, ocean } = palette;
  const height = canvas.height;
  const rowChunk = 12;
  for (let y0 = 0; y0 < height; y0 += rowChunk) {
    const yEnd = Math.min(height, y0 + rowChunk);
    for (let y = y0; y < yEnd; y++) {
      const latitude = Math.PI * (0.5 - y / (height - 1));
      const cosLat = Math.cos(latitude), sinLat = Math.sin(latitude);
      for (let x = 0; x < canvas.width; x++) {
        const longitude = (x / canvas.width) * Math.PI * 2;
        const dx = cosLat * Math.cos(longitude), dy = sinLat, dz = cosLat * Math.sin(longitude);
        // Four spherical noise bands give continents, regional terrain, fine relief and micro-detail.
        // A single 3D lattice sample per band is much cheaper than nested FBM at 2K.
        const broad = noise3(dx * 3.4, dy * 3.4, dz * 3.4, seed);
        const medium = noise3(dx * 15, dy * 15, dz * 15, seed + 71);
        const fine = noise3(dx * 64, dy * 64, dz * 64, seed + 149);
        const micro = noise3(dx * 190, dy * 190, dz * 190, seed + 307);
        let elevation = broad * 0.48 + medium * 0.27 + fine * 0.17 + micro * 0.08;
        if (gas) {
          const bandFrequency = family === "gas-giant" ? 31 : 17;
          const band = Math.sin(latitude * bandFrequency + broad * 0.42 + medium * 0.12);
          elevation = band * 0.86 + broad * 0.1 + medium * 0.04;
        }
        const t = THREE.MathUtils.clamp(0.5 + elevation * (gas ? 0.48 : 1.12), 0, 1);
        const blend = t < 0.5 ? t * 2 : (t - 0.5) * 2;
        let r = t < 0.5 ? low.r + (mid.r - low.r) * blend : mid.r + (high.r - mid.r) * blend;
        let g = t < 0.5 ? low.g + (mid.g - low.g) * blend : mid.g + (high.g - mid.g) * blend;
        let b = t < 0.5 ? low.b + (mid.b - low.b) * blend : mid.b + (high.b - mid.b) * blend;
        if (family === "oceanic" && ocean) {
          const land = smooth(THREE.MathUtils.clamp((elevation + 0.06) * 4.2, 0, 1));
          r = ocean.r + (r - ocean.r) * land;
          g = ocean.g + (g - ocean.g) * land;
          b = ocean.b + (b - ocean.b) * land;
        }
        if (family === "icy" || family === "ice-giant") {
          const polar = Math.pow(Math.abs(sinLat), 10) * 0.24;
          r += (high.r - r) * polar;
          g += (high.g - g) * polar;
          b += (high.b - b) * polar;
        }
        // Subtle high-frequency mineral/ice variation breaks up smooth color bands without pixel noise.
        const grain = micro * (gas ? 0.008 : 0.035);
        const index = (y * canvas.width + x) * 4;
        image.data[index] = Math.round(THREE.MathUtils.clamp(r + grain, 0, 1) * 255);
        image.data[index + 1] = Math.round(THREE.MathUtils.clamp(g + grain, 0, 1) * 255);
        image.data[index + 2] = Math.round(THREE.MathUtils.clamp(b + grain, 0, 1) * 255);
        image.data[index + 3] = 255;
      }
    }
    if (yEnd < height) await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  }
  context.putImageData(image, 0, 0);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.LinearSRGBColorSpace;
  texture.wrapS = THREE.RepeatWrapping;
  texture.wrapT = THREE.ClampToEdgeWrapping;
  texture.anisotropy = 8;
  texture.generateMipmaps = true;
  texture.minFilter = THREE.LinearMipmapLinearFilter;
  texture.magFilter = THREE.LinearFilter;
  return texture;
}

/**
 * Replaces the quick 256px albedo with a 2048px texture after the scene is interactive.
 * The same seeded procedural recipe is used, so the surface pattern remains stable.
 */
export async function upgradePlanetTexture(mesh: THREE.Mesh, body: OrbitalBody): Promise<boolean> {
  const material = mesh.material;
  if (!(material instanceof THREE.MeshStandardMaterial) && !(material instanceof THREE.MeshBasicMaterial)) return false;
  if (mesh.userData.surfaceTextureResolution >= 2048) return false;
  const highResolution = await makeDetailedSurfaceTexture(classifySurface(body), hashString(body.id), 2048);
  const previous = material.map;
  material.map = highResolution;
  if (material instanceof THREE.MeshStandardMaterial) {
    material.emissiveMap = highResolution;
    material.bumpMap = highResolution;
    material.bumpScale = body.massKg > 8e25 ? 0.0008 : 0.004;
  }
  material.needsUpdate = true;
  mesh.userData.surfaceTextureResolution = 2048;
  previous?.dispose();
  return true;
}

/**
 * Generates the complete visible envelope: displaced surface/top-of-clouds plus
 * a static atmospheric scattering shell. It deliberately has no API or import
 * path for crust, mantle, core, or subsurface layers.
 */
export function generatePlanetTexture(
  body: OrbitalBody,
  options: TextureGeneratorOptions = {}
): GeneratedSurface {
  const family = classifySurface(body);
  const seed = hashString(options.seed ?? body.id);
  const radius = body.radiusM;
  const size = options.textureSize ?? 256;
  const gas = family === "gas-giant" || family === "ice-giant";
  const largeBody = radius >= 1e6;
  const geometry = new THREE.SphereGeometry(1, gas ? 96 : largeBody ? 128 : 48, gas ? 64 : largeBody ? 96 : 32);
  if (!gas) {
    const position = geometry.getAttribute("position") as THREE.BufferAttribute;
    const direction = new THREE.Vector3();
    for (let i = 0; i < position.count; i++) {
      direction.fromBufferAttribute(position, i).normalize();
      const relief = surfaceHeight(direction, family, seed);
      position.setXYZ(i, direction.x * (1 + relief), direction.y * (1 + relief), direction.z * (1 + relief));
    }
    position.needsUpdate = true;
    geometry.computeVertexNormals();
  }
  const texture = makeSurfaceTexture(family, seed, size);
  const material = new THREE.MeshStandardMaterial({
    map: texture,
    // A restrained self-lit albedo floor keeps procedural surface detail visible
    // even when the AU-scale direct-light path is temporarily underpowered.
    emissive: 0xffffff,
    emissiveMap: texture,
    emissiveIntensity: 0.015,
    color: 0xffffff,
    roughness: gas ? 0.94 : family === "icy" ? 0.78 : 0.9,
    metalness: 0,
  });
  const mesh = new THREE.Mesh(geometry, material);
  mesh.userData.surfaceTextureResolution = size;
  mesh.scale.setScalar(radius);
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  const atmosphere = options.atmosphere === false ? null : makeAtmosphere(1, family, body.id);
  if (atmosphere) mesh.add(atmosphere);
  return { mesh, atmosphere, family, renderDomain: "surface-to-atmosphere-top" };
}
