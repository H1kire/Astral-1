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

const EARTH_TERRAIN = {
  deepOcean: new THREE.Color("#061b3b"),
  shelfOcean: new THREE.Color("#176184"),
  lowland: new THREE.Color("#477247"),
  temperate: new THREE.Color("#8a9560"),
  highland: new THREE.Color("#a58a68"),
  mountain: new THREE.Color("#c2b9a5"),
  ice: new THREE.Color("#f0f3f2")
};
const MARS_TERRAIN = {
  lowland: new THREE.Color("#71392d"),
  midland: new THREE.Color("#a84e35"),
  highland: new THREE.Color("#d27b4d"),
  basalt: new THREE.Color("#49352f"),
  dust: new THREE.Color("#d99a68"),
  ice: new THREE.Color("#e4ded4")
};

function mixColor(a: THREE.Color, b: THREE.Color, amount: number): [number, number, number] {
  const t = THREE.MathUtils.clamp(amount, 0, 1);
  return [
    THREE.MathUtils.lerp(a.r, b.r, t),
    THREE.MathUtils.lerp(a.g, b.g, t),
    THREE.MathUtils.lerp(a.b, b.b, t)
  ];
}

interface SurfaceSample { color: [number, number, number]; height: number; }

function sampleSurface(family: SurfaceFamily, bodyId: string, dx: number, dy: number, dz: number, seed: number): SurfaceSample {
  const warp = noise3(dx * 1.7, dy * 1.7, dz * 1.7, seed + 17);
  const wx = dx + warp * 0.12, wy = dy + warp * 0.12, wz = dz + warp * 0.12;
  const broad = noise3(wx * 3.4, wy * 3.4, wz * 3.4, seed);
  const medium = noise3(dx * 15, dy * 15, dz * 15, seed + 71);
  const fine = noise3(dx * 62, dy * 62, dz * 62, seed + 149);
  const latitude = Math.asin(THREE.MathUtils.clamp(dy, -1, 1));
  const sinLat = Math.sin(latitude);
  const id = bodyId.toLowerCase();

  if (id === "earth") {
    const continent = broad * 0.78 + medium * 0.22;
    const landMask = smooth(THREE.MathUtils.clamp((continent - 0.035) * 7.2 + 0.5, 0, 1));
    const shelf = smooth(THREE.MathUtils.clamp((continent + 0.48) * 1.7, 0, 1));
    const ocean = mixColor(EARTH_TERRAIN.deepOcean, EARTH_TERRAIN.shelfOcean, shelf);
    const terrain = THREE.MathUtils.clamp(0.5 + broad * 0.72 + medium * 0.22 + fine * 0.12, 0, 1);
    const vegetation = mixColor(EARTH_TERRAIN.lowland, EARTH_TERRAIN.temperate, smooth(terrain * 1.35));
    const highland = mixColor(EARTH_TERRAIN.highland, EARTH_TERRAIN.mountain, smooth((terrain - 0.55) * 2.1));
    const land = terrain < 0.55 ? vegetation : highland;
    const color: [number, number, number] = [
      THREE.MathUtils.lerp(ocean[0], land[0], landMask),
      THREE.MathUtils.lerp(ocean[1], land[1], landMask),
      THREE.MathUtils.lerp(ocean[2], land[2], landMask)
    ];
    const polarIce = smooth(THREE.MathUtils.clamp((Math.abs(sinLat) - 0.82) * 8, 0, 1));
    const finalColor = mixColor(new THREE.Color().setRGB(color[0], color[1], color[2]), EARTH_TERRAIN.ice, polarIce);
    const mountainRelief = smooth(THREE.MathUtils.clamp((fine * 0.55 + medium * 0.45 - 0.38) * 4, 0, 1));
    const height = THREE.MathUtils.clamp(0.34 + landMask * (0.32 + terrain * 0.2 + mountainRelief * 0.14), 0, 1);
    return { color: finalColor, height };
  }

  if (id === "mars") {
    const regionalHeight = broad * 0.68 + medium * 0.32;
    const terrain = THREE.MathUtils.clamp(0.5 + regionalHeight * 0.72 + fine * 0.12, 0, 1);
    const lowToMid = mixColor(MARS_TERRAIN.lowland, MARS_TERRAIN.midland, smooth(terrain * 1.5));
    const midToHigh = mixColor(MARS_TERRAIN.midland, MARS_TERRAIN.highland, smooth((terrain - 0.45) * 1.8));
    const base = terrain < 0.45 ? lowToMid : midToHigh;
    const basaltMask = smooth(THREE.MathUtils.clamp((-medium - 0.25) * 3.2, 0, 1)) * 0.52;
    const colorWithBasalt = mixColor(new THREE.Color().setRGB(base[0], base[1], base[2]), MARS_TERRAIN.basalt, basaltMask);
    const dustVariation = smooth(THREE.MathUtils.clamp((fine + 0.4) * 1.5, 0, 1)) * 0.16;
    const dusty = mixColor(new THREE.Color().setRGB(...colorWithBasalt), MARS_TERRAIN.dust, dustVariation);
    const polarIce = smooth(THREE.MathUtils.clamp((Math.abs(sinLat) - 0.91) * 18, 0, 1));
    const finalColor = mixColor(new THREE.Color().setRGB(...dusty), MARS_TERRAIN.ice, polarIce);
    const crateredRelief = 1 - Math.abs(fine);
    const height = THREE.MathUtils.clamp(0.42 + regionalHeight * 0.3 + crateredRelief * 0.12, 0, 1);
    return { color: finalColor, height };
  }

  const gas = family === "gas-giant" || family === "ice-giant";
  let elevation = broad * 0.58 + medium * 0.27 + fine * 0.15;
  if (gas) {
    const bandFrequency = family === "gas-giant" ? 31 : 17;
    const band = Math.sin(latitude * bandFrequency + broad * 0.42 + medium * 0.12);
    elevation = band * 0.86 + broad * 0.1 + medium * 0.04;
  }
  const palette = PALETTES[family];
  const t = THREE.MathUtils.clamp(0.5 + elevation * (gas ? 0.48 : 1.08), 0, 1);
  const blend = t < 0.5 ? t * 2 : (t - 0.5) * 2;
  let color = mixColor(palette.low, palette.mid, t < 0.5 ? blend : 1);
  if (t >= 0.5) color = mixColor(palette.mid, palette.high, blend);
  if ((family === "icy" || family === "ice-giant") && Math.abs(sinLat) > 0.7) {
    color = mixColor(new THREE.Color().setRGB(...color), palette.high, Math.pow(Math.abs(sinLat), 10) * 0.28);
  }
  return { color, height: THREE.MathUtils.clamp(0.5 + elevation * 0.32, 0, 1) };
}

function makeCanvasTexture(canvas: HTMLCanvasElement, colorData: boolean): THREE.CanvasTexture {
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = colorData ? THREE.LinearSRGBColorSpace : THREE.NoColorSpace;
  texture.wrapS = THREE.RepeatWrapping;
  texture.wrapT = THREE.ClampToEdgeWrapping;
  texture.anisotropy = 8;
  texture.generateMipmaps = true;
  texture.minFilter = THREE.LinearMipmapLinearFilter;
  texture.magFilter = THREE.LinearFilter;
  return texture;
}

function makeSurfaceTexture(family: SurfaceFamily, bodyId: string, seed: number, size: number): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = Math.max(2, Math.floor(size / 2));
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Canvas 2D context is unavailable for procedural surface generation.");
  const image = context.createImageData(canvas.width, canvas.height);
  const height = canvas.height;
  for (let y = 0; y < height; y++) {
    const latitude = Math.PI * (0.5 - y / (height - 1));
    const cosLat = Math.cos(latitude), sinLat = Math.sin(latitude);
    for (let x = 0; x < canvas.width; x++) {
      const longitude = (x / canvas.width) * Math.PI * 2;
      const sample = sampleSurface(family, bodyId, cosLat * Math.cos(longitude), sinLat, cosLat * Math.sin(longitude), seed);
      const index = (y * canvas.width + x) * 4;
      image.data[index] = Math.round(THREE.MathUtils.clamp(sample.color[0], 0, 1) * 255);
      image.data[index + 1] = Math.round(THREE.MathUtils.clamp(sample.color[1], 0, 1) * 255);
      image.data[index + 2] = Math.round(THREE.MathUtils.clamp(sample.color[2], 0, 1) * 255);
      image.data[index + 3] = 255;
    }
  }
  context.putImageData(image, 0, 0);
  return makeCanvasTexture(canvas, true);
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
interface DetailedSurfaceTextures {
  color: THREE.CanvasTexture;
  height: THREE.CanvasTexture;
}

async function makeDetailedSurfaceTexture(body: OrbitalBody, size: number): Promise<DetailedSurfaceTextures> {
  const family = classifySurface(body);
  const seed = hashString(body.id);
  // 16K is the uploaded texture size; generate its coherent landforms at 4K
  // and upscale smoothly. This avoids a multi-gigabyte CPU-side pixel buffer.
  const workingSize = size >= 16384 ? 4096 : size;
  const workingCanvas = document.createElement("canvas");
  workingCanvas.width = workingSize;
  workingCanvas.height = Math.max(2, Math.floor(workingSize / 2));
  const context = workingCanvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Canvas 2D context is unavailable for detailed surface generation.");
  const image = context.createImageData(workingCanvas.width, workingCanvas.height);
  const heightImage = context.createImageData(workingCanvas.width, workingCanvas.height);
  const width = workingCanvas.width, height = workingCanvas.height;
  const rowChunk = 8;
  for (let y0 = 0; y0 < height; y0 += rowChunk) {
    const yEnd = Math.min(height, y0 + rowChunk);
    for (let y = y0; y < yEnd; y++) {
      const latitude = Math.PI * (0.5 - y / (height - 1));
      const cosLat = Math.cos(latitude), sinLat = Math.sin(latitude);
      for (let x = 0; x < width; x++) {
        const longitude = (x / width) * Math.PI * 2;
        const sample = sampleSurface(family, body.id, cosLat * Math.cos(longitude), sinLat, cosLat * Math.sin(longitude), seed);
        const index = (y * width + x) * 4;
        image.data[index] = Math.round(THREE.MathUtils.clamp(sample.color[0], 0, 1) * 255);
        image.data[index + 1] = Math.round(THREE.MathUtils.clamp(sample.color[1], 0, 1) * 255);
        image.data[index + 2] = Math.round(THREE.MathUtils.clamp(sample.color[2], 0, 1) * 255);
        image.data[index + 3] = 255;
        const h = Math.round(THREE.MathUtils.clamp(sample.height, 0, 1) * 255);
        heightImage.data[index] = h;
        heightImage.data[index + 1] = h;
        heightImage.data[index + 2] = h;
        heightImage.data[index + 3] = 255;
      }
    }
    if (yEnd < height) await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  }
  context.putImageData(image, 0, 0);
  const heightCanvas = document.createElement("canvas");
  heightCanvas.width = width;
  heightCanvas.height = height;
  const heightContext = heightCanvas.getContext("2d");
  if (!heightContext) throw new Error("Canvas 2D context is unavailable for terrain height generation.");
  heightContext.putImageData(heightImage, 0, 0);

  let colorCanvas = workingCanvas;
  if (size !== workingSize) {
    colorCanvas = document.createElement("canvas");
    colorCanvas.width = size;
    colorCanvas.height = Math.max(2, Math.floor(size / 2));
    const colorContext = colorCanvas.getContext("2d");
    if (!colorContext) throw new Error("Canvas 2D context is unavailable for 16K texture assembly.");
    colorContext.imageSmoothingEnabled = true;
    colorContext.imageSmoothingQuality = "high";
    colorContext.drawImage(workingCanvas, 0, 0, colorCanvas.width, colorCanvas.height);
  }
  return {
    color: makeCanvasTexture(colorCanvas, true),
    height: makeCanvasTexture(heightCanvas, false)
  };
}

/**
 * Replaces the quick 256px albedo with a 2048px texture after the scene is interactive.
 * The same seeded procedural recipe is used, so the surface pattern remains stable.
 */
export async function upgradePlanetTexture(mesh: THREE.Mesh, body: OrbitalBody, resolution = 2048): Promise<boolean> {
  const material = mesh.material;
  if (!(material instanceof THREE.MeshStandardMaterial) && !(material instanceof THREE.MeshBasicMaterial)) return false;
  if (mesh.userData.surfaceTextureResolution >= resolution) return false;
  const detailed = await makeDetailedSurfaceTexture(body, resolution);
  const previousMap = material.map;
  const previousBump = material instanceof THREE.MeshStandardMaterial ? material.bumpMap : null;
  material.map = detailed.color;
  if (material instanceof THREE.MeshStandardMaterial) {
    material.emissiveMap = detailed.color;
    material.bumpMap = detailed.height;
    material.bumpScale = body.id === "earth" ? 0.0014 : body.id === "mars" ? 0.0022 : body.massKg > 8e25 ? 0.0008 : 0.0016;
  }
  material.needsUpdate = true;
  mesh.userData.surfaceTextureResolution = resolution;
  previousMap?.dispose();
  if (previousBump && previousBump !== previousMap) previousBump.dispose();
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
  const texture = makeSurfaceTexture(family, body.id, seed, size);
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
