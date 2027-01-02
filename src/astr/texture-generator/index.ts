import * as THREE from "three";
import type { OrbitalBody, SurfacePassport } from "../../physics";
import type { CompressedSurfaceCache, Ktx2SurfaceTileData, RasterizedSurfaceCheckpoint } from "./surface-cache";
import { encodeRasterizedSurfacePngTiles, rasterizeSurfacePngTiles, type RasterizedSurfacePngTile } from "./surface-ktx2";
import { restoreKtx2SurfaceBase } from "./surface-ktx2-renderer";
import { applyAtmosphericAlbedo } from "../scene/planetary-atmosphere";
import { equirectangularLatitudeAt, equirectangularLongitudeAt } from "./surface-raster-coordinates";

export type SurfaceFamily = "rocky" | "icy" | "oceanic" | "gas-giant" | "ice-giant";

export interface SurfaceGenerationProgress {
  phase: "rasterize" | "package" | "encode" | "transcode";
  completed: number;
  total: number;
  stage?: "color" | "height";
  state?: "started" | "completed";
  durationMs?: number;
  tile?: number;
  tilesTotal?: number;
}

export interface TextureGeneratorOptions {
  seed?: string;
  textureSize?: number;
  atmosphere?: boolean;
}

export interface GeneratedSurface {
  mesh: THREE.Mesh<THREE.SphereGeometry, THREE.MeshStandardMaterial>;
  atmosphere: THREE.Mesh | null;
  family: SurfaceFamily;
  /** The generated shell is a visual envelope only; it contains no crust or mantle data. */
  renderDomain: "surface-to-atmosphere-top";
}

const ROCKY_IDS = new Set(["mercury", "venus", "earth", "mars", "moon", "phobos", "deimos", "io"]);
const ICE_IDS = new Set(["charon", "pluto", "europa", "ganymede", "callisto", "enceladus", "tethys", "dione", "rhea", "iapetus", "miranda", "ariel", "umbriel", "titania", "oberon", "triton", "nereid", "titan"]);
const OCEAN_IDS = new Set(["earth"]);
const GAS_IDS = new Set(["jupiter", "saturn"]);
const ICE_GIANT_IDS = new Set(["uranus", "neptune"]);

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

function fract(value:number):number{return value-Math.floor(value);}

function domainWarp3D(x:number,y:number,z:number,seed:number,strength:number,frequency:number):[number,number,number]{
  const ox=noise3(x*frequency+17.1,y*frequency-3.7,z*frequency+8.2,seed+11);
  const oy=noise3(x*frequency-9.4,y*frequency+21.3,z*frequency-4.8,seed+23);
  const oz=noise3(x*frequency+5.6,y*frequency+12.8,z*frequency+19.7,seed+37);
  return [x+ox*strength,y+oy*strength,z+oz*strength];
}

function ridgedFbm(x:number,y:number,z:number,seed:number,octaves=4):number{
  let sum=0,amplitude=0.5,norm=0,frequency=1;
  for(let i=0;i<octaves;i++){
    const ridge=1-Math.abs(noise3(x*frequency,y*frequency,z*frequency,seed+i*809));
    sum+=ridge*amplitude;norm+=amplitude;amplitude*=0.48;frequency*=2.07;
  }
  return sum/Math.max(1e-6,norm);
}

/** A low-cost 3D cellular feature field used to shape irregular impact basins. */
function cellularCrater3(x:number,y:number,z:number,seed:number):{distance:number;variation:number}{
  const ix=Math.floor(x),iy=Math.floor(y),iz=Math.floor(z);
  let nearest=Number.POSITIVE_INFINITY;
  // Search a full 3×3×3 neighborhood. Omitting negative-side cells
  // creates discontinuities at integer lattice boundaries that show up as
  // square patches in the equirectangular texture.
  for(let dz=-1;dz<=1;dz++)for(let dy=-1;dy<=1;dy++)for(let dx=-1;dx<=1;dx++){
    const cx=ix+dx,cy=iy+dy,cz=iz+dz;
    const h=hash3(cx,cy,cz,seed);
    const px=cx+0.18+fract(h*17.13+0.31)*0.64;
    const py=cy+0.18+fract(h*31.71+0.73)*0.64;
    const pz=cz+0.18+fract(h*47.93+0.17)*0.64;
    const ox=x-px,oy=y-py,oz=z-pz;
    const distance=ox*ox+oy*oy+oz*oz;
    if(distance<nearest)nearest=distance;
  }
  // Radius variation must itself be continuous: using the winning cell's
  // hash directly makes crater size jump when the nearest cell changes.
  const radiusVariation=(noise3(x*2.35,y*2.35,z*2.35,seed+97)+1)*0.5;
  return {distance:Math.sqrt(nearest),variation:radiusVariation};
}

function sphericalPatch(dx:number,dy:number,dz:number,cx:number,cy:number,cz:number,threshold:number,softness:number):number{
  const inverse=1/Math.max(1e-9,Math.hypot(cx,cy,cz));
  const dot=dx*cx*inverse+dy*cy*inverse+dz*cz*inverse;
  return smooth(THREE.MathUtils.clamp((dot-threshold)*softness,0,1));
}

type SurfaceArchetype = {
  macroContrast: number;
  detailContrast: number;
  impactScale: number;
  impactVisibility: number;
  tectonicActivity: number;
  volatileActivity: number;
};

/**
 * Procedural reference library distilled from Solar-System surface families:
 * Earth-like ocean/continents, Mars-like dusty basalt, ancient airless rock,
 * young fractured ice, old cratered ice, cryovolcanic moons and giant atmospheres.
 * PSFE bodies select a family profile, then receive deterministic seed variation.
 */
const SOL_REFERENCE_ARCHETYPES: Record<string, Partial<SurfaceArchetype>> = {
  earth: { macroContrast: 1.18, detailContrast: 0.92, impactScale: 0.35, impactVisibility: 0.12, tectonicActivity: 1.25, volatileActivity: 0.85 },
  mars: { macroContrast: 1.24, detailContrast: 1.12, impactScale: 1.18, impactVisibility: 0.88, tectonicActivity: 0.42, volatileActivity: 0.16 },
  mercury: { macroContrast: 0.9, detailContrast: 0.82, impactScale: 1.3, impactVisibility: 1.22, tectonicActivity: 0.12, volatileActivity: 0.02 },
  moon: { macroContrast: 1.12, detailContrast: 0.9, impactScale: 1.35, impactVisibility: 1.25, tectonicActivity: 0.08, volatileActivity: 0.02 },
  io: { macroContrast: 1.05, detailContrast: 1.28, impactScale: 0.48, impactVisibility: 0.22, tectonicActivity: 1.55, volatileActivity: 0.08 },
  europa: { macroContrast: 0.74, detailContrast: 1.2, impactScale: 0.58, impactVisibility: 0.34, tectonicActivity: 1.38, volatileActivity: 1.25 },
  ganymede: { macroContrast: 1.08, detailContrast: 1.04, impactScale: 0.98, impactVisibility: 0.72, tectonicActivity: 0.72, volatileActivity: 0.72 },
  callisto: { macroContrast: 0.92, detailContrast: 0.78, impactScale: 1.42, impactVisibility: 1.28, tectonicActivity: 0.08, volatileActivity: 0.2 },
  enceladus: { macroContrast: 0.68, detailContrast: 1.3, impactScale: 0.36, impactVisibility: 0.16, tectonicActivity: 1.62, volatileActivity: 1.5 },
  titan: { macroContrast: 1.22, detailContrast: 1.1, impactScale: 0.62, impactVisibility: 0.3, tectonicActivity: 0.62, volatileActivity: 1.55 },
  triton: { macroContrast: 0.88, detailContrast: 0.98, impactScale: 0.64, impactVisibility: 0.4, tectonicActivity: 0.9, volatileActivity: 1.42 },
  phobos: { macroContrast: 1.32, detailContrast: 1.18, impactScale: 1.48, impactVisibility: 1.34, tectonicActivity: 0.16, volatileActivity: 0.03 },
  deimos: { macroContrast: 0.82, detailContrast: 0.76, impactScale: 1.08, impactVisibility: 0.94, tectonicActivity: 0.08, volatileActivity: 0.02 },
  charon: { macroContrast: 1.02, detailContrast: 0.94, impactScale: 1.06, impactVisibility: 0.82, tectonicActivity: 0.48, volatileActivity: 0.56 },
  miranda: { macroContrast: 1.18, detailContrast: 1.34, impactScale: 0.46, impactVisibility: 0.24, tectonicActivity: 1.72, volatileActivity: 1.08 },
  ariel: { macroContrast: 1.06, detailContrast: 1.22, impactScale: 0.62, impactVisibility: 0.38, tectonicActivity: 1.42, volatileActivity: 1.12 },
  umbriel: { macroContrast: 0.78, detailContrast: 0.82, impactScale: 1.22, impactVisibility: 1.08, tectonicActivity: 0.22, volatileActivity: 0.42 },
  titania: { macroContrast: 1.12, detailContrast: 1.08, impactScale: 0.84, impactVisibility: 0.62, tectonicActivity: 0.94, volatileActivity: 0.88 },
  oberon: { macroContrast: 0.94, detailContrast: 0.88, impactScale: 1.18, impactVisibility: 1.02, tectonicActivity: 0.36, volatileActivity: 0.48 },
  rhea: { macroContrast: 0.88, detailContrast: 0.96, impactScale: 1.08, impactVisibility: 0.92, tectonicActivity: 0.32, volatileActivity: 0.34 },
  dione: { macroContrast: 0.98, detailContrast: 1.08, impactScale: 0.92, impactVisibility: 0.78, tectonicActivity: 0.78, volatileActivity: 0.66 },
  tethys: { macroContrast: 0.82, detailContrast: 1.04, impactScale: 0.86, impactVisibility: 0.74, tectonicActivity: 0.72, volatileActivity: 0.72 },
  iapetus: { macroContrast: 1.28, detailContrast: 1.16, impactScale: 1.14, impactVisibility: 1.02, tectonicActivity: 0.34, volatileActivity: 0.18 },
  jupiter: { macroContrast: 1.15, detailContrast: 1.25, impactScale: 0, impactVisibility: 0, tectonicActivity: 0.3, volatileActivity: 0.45 },
  saturn: { macroContrast: 0.88, detailContrast: 1.12, impactScale: 0, impactVisibility: 0, tectonicActivity: 0.22, volatileActivity: 0.38 },
  uranus: { macroContrast: 0.72, detailContrast: 0.86, impactScale: 0, impactVisibility: 0, tectonicActivity: 0.18, volatileActivity: 0.62 },
  neptune: { macroContrast: 1.08, detailContrast: 1.18, impactScale: 0, impactVisibility: 0, tectonicActivity: 0.32, volatileActivity: 0.74 }
};

function resolveSurfaceArchetype(family: SurfaceFamily, bodyId: string, seed: number, passport?: SurfacePassport | null): SurfaceArchetype {
  const defaults: Record<SurfaceFamily, SurfaceArchetype> = {
    rocky: { macroContrast: 1, detailContrast: 1, impactScale: 1, impactVisibility: 0.9, tectonicActivity: 0.45, volatileActivity: 0.08 },
    icy: { macroContrast: 0.92, detailContrast: 1.08, impactScale: 0.88, impactVisibility: 0.72, tectonicActivity: 0.62, volatileActivity: 0.82 },
    oceanic: { macroContrast: 1.08, detailContrast: 0.94, impactScale: 0.3, impactVisibility: 0.12, tectonicActivity: 1.1, volatileActivity: 0.92 },
    "gas-giant": { macroContrast: 1.05, detailContrast: 1.12, impactScale: 0, impactVisibility: 0, tectonicActivity: 0.2, volatileActivity: 0.45 },
    "ice-giant": { macroContrast: 0.9, detailContrast: 1.04, impactScale: 0, impactVisibility: 0, tectonicActivity: 0.16, volatileActivity: 0.7 }
  };
  const profile = { ...defaults[family], ...SOL_REFERENCE_ARCHETYPES[bodyId] };
  const variation = (noise3(seed * 0.000013, seed * 0.000021, seed * 0.000031, seed ^ 0x5f3759df) + 1) * 0.5;
  const signed = variation * 2 - 1;
  const result: SurfaceArchetype = {
    macroContrast: profile.macroContrast * (1 + signed * 0.12),
    detailContrast: profile.detailContrast * (1 - signed * 0.16),
    impactScale: profile.impactScale * (1 + signed * 0.18),
    impactVisibility: profile.impactVisibility * (1 + signed * 0.2),
    tectonicActivity: profile.tectonicActivity * (1 + signed * 0.22),
    volatileActivity: profile.volatileActivity * (1 - signed * 0.18)
  };
  // PSFE composition is a physical modifier layered over the visual archetype.
  // Missing passport fields leave the reference archetype unchanged.
  const crust = passport?.structure?.crust?.regions?.flatMap(region => region.layers ?? []) ?? [];
  const minerals = passport?.structure?.materialComposition?.layers?.flatMap(layer => layer.mineralInventory ?? []) ?? [];
  const elements = [
    ...crust.flatMap(layer => layer.elementalMassFractions ?? []),
    ...(passport?.structure?.materialComposition?.layers?.flatMap(layer => layer.elementalInventory ?? []) ?? [])
  ];
  const fraction = (names: string[]) => {
    const mineralMass = minerals.filter(item => names.includes(item.mineral.toLowerCase())).reduce((sum, item) => sum + item.massFractionOfSolid, 0);
    const elementMass = elements.filter(item => names.includes(item.element.toLowerCase())).reduce((sum, item) => sum + ("massFraction" in item ? item.massFraction : item.massFractionOfSolid), 0);
    return THREE.MathUtils.clamp(Math.max(mineralMass, elementMass), 0, 1);
  };
  const iron = fraction(["iron", "ironoxide", "hematite", "magnetite", "fayalite"]);
  const silicate = fraction(["silicon", "silicate", "forsterite", "enstatite", "olivine", "pyroxene"]);
  const carbon = fraction(["carbon", "graphite", "organicmatter", "organic"]);
  const waterIce = fraction(["waterice", "ice", "h2o"]);
  const sulfur = fraction(["sulfur", "sulphur", "sulfide", "troilite"]);
  const methane = (passport?.atmosphereProfile?.layers ?? []).flatMap(layer => layer.composition ?? [])
    .filter(item => item.constituent.toLowerCase() === "methane").reduce((sum, item) => sum + item.massFraction, 0);
  const co2 = (passport?.atmosphereProfile?.layers ?? []).flatMap(layer => layer.composition ?? [])
    .filter(item => item.constituent.toLowerCase() === "carbondioxide").reduce((sum, item) => sum + item.massFraction, 0);
  const pressure = passport?.atmosphereProfile?.surfacePressurePa ?? 0;
  result.macroContrast *= 1 + iron * 0.16 + silicate * 0.08 + waterIce * 0.06;
  result.detailContrast *= 1 + carbon * 0.18 + sulfur * 0.12;
  result.tectonicActivity *= 1 + (silicate + iron) * 0.08;
  result.volatileActivity *= 1 + waterIce * 0.22 + methane * 0.3;
  result.impactVisibility *= 1 - THREE.MathUtils.clamp(Math.log10(1 + pressure) / 12, 0, 0.65);
  result.impactScale *= 1 - THREE.MathUtils.clamp(pressure / 1.0e8, 0, 0.45);
  return result;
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

function surfaceHeight(direction: THREE.Vector3, family: SurfaceFamily, seed: number, bodyId: string): number {
  const id = bodyId.toLowerCase();
  const archetype = SOL_REFERENCE_ARCHETYPES[id];
  const warped = domainWarp3D(direction.x, direction.y, direction.z, seed + 401, 0.16, 2.4);
  const broad = fbm(warped[0] * 3.2, warped[1] * 3.2, warped[2] * 3.2, seed, 6);
  const detail = fbm(warped[0] * 23, warped[1] * 23, warped[2] * 23, seed + 71, 5);
  const ridges = ridgedFbm(warped[0] * 8.5, warped[1] * 8.5, warped[2] * 8.5, seed + 149, 5);
  const tectonic = archetype?.tectonicActivity ?? (family === "icy" ? 0.7 : 0.35);
  const impact = archetype?.impactVisibility ?? (family === "icy" ? 0.7 : 0.9);
  const volatile = archetype?.volatileActivity ?? 0.1;
  const craterScale = id === "callisto" || id === "moon" ? 15 : 10;
  const cellular = cellularCrater3(direction.x * craterScale, direction.y * craterScale, direction.z * craterScale, seed + 911);
  const craterRadius = 0.30 + cellular.variation * 0.16;
  const craterRim = Math.exp(-Math.pow((cellular.distance - craterRadius) * 13, 2));
  const craterBasin = Math.exp(-Math.pow(cellular.distance / Math.max(0.12, craterRadius * 0.78), 2));
  const craterRelief = (craterRim * 0.72 - craterBasin * 0.48) * impact;
  const fracture = Math.pow(Math.max(0, ridges - 0.48), 1.7) * tectonic;
  const cryovolcanic = Math.pow(Math.max(0, fbm(direction.x * 5, direction.y * 5, direction.z * 5, seed + 1709, 4)), 2) * volatile;
  const amplitude = family === "icy" ? 0.0065 : family === "oceanic" ? 0.0022 : 0.0048;
  return amplitude * (broad * 0.48 + detail * 0.13 + (ridges - 0.5) * 0.08
    + craterRelief * 0.34 + fracture * 0.16 + cryovolcanic * 0.08);
}

/** Deterministic relief sampler exposed for regression tests and LOD parity checks. */
export function surfaceReliefForTests(bodyId: string, direction: readonly [number, number, number], seed = 1): number {
  const body = { id: bodyId, massKg: 7.3e22, radiusM: 1.7e6 };
  const family = classifySurface(body);
  const vector = new THREE.Vector3(direction[0], direction[1], direction[2]).normalize();
  return surfaceHeight(vector, family, seed, bodyId);
}


type RGB = readonly [number, number, number];
const rgbPaletteCache = new Map<string, RGB>();
const toRgb = (hex: string): RGB => {
  const cached = rgbPaletteCache.get(hex);
  if (cached) return cached;
  const color = new THREE.Color(hex);
  const value: RGB = [color.r, color.g, color.b];
  rgbPaletteCache.set(hex, value);
  return value;
};
const EARTH_TERRAIN = {
  deepOcean: toRgb("#061b3b"),
  shelfOcean: toRgb("#176184"),
  lowland: toRgb("#477247"),
  temperate: toRgb("#8a9560"),
  highland: toRgb("#a58a68"),
  mountain: toRgb("#c2b9a5"),
  ice: toRgb("#f0f3f2")
};
const MARS_TERRAIN = {
  lowland: toRgb("#71392d"),
  midland: toRgb("#a84e35"),
  highland: toRgb("#d27b4d"),
  basalt: toRgb("#49352f"),
  dust: toRgb("#d99a68"),
  ice: toRgb("#e4ded4")
};
const PALETTE_RGB: Record<SurfaceFamily, { low: RGB; mid: RGB; high: RGB }> = {
  rocky: { low: toRgb("#292b2d"), mid: toRgb("#927b62"), high: toRgb("#d2c8b5") },
  icy: { low: toRgb("#35414a"), mid: toRgb("#aabac4"), high: toRgb("#f1f4f4") },
  oceanic: { low: toRgb("#102d4a"), mid: toRgb("#347a91"), high: toRgb("#c8c5ad") },
  "gas-giant": { low: toRgb("#765744"), mid: toRgb("#c6a17e"), high: toRgb("#ead8b6") },
  "ice-giant": { low: toRgb("#285c78"), mid: toRgb("#68b0c1"), high: toRgb("#c4e2e4") }
};

// Compact satellites have very different surface materials despite sharing a
// small visual scale. Keep their mineral/ice palettes explicit instead of
// collapsing them into one generic grey or cyan moon texture.
const SMALL_MOON_PALETTES: Record<string, { base: string; bright: string; dark: string; accent: string }> = {
  amalthea: { base: "#87634f", bright: "#b28b6b", dark: "#59483e", accent: "#c49a72" },
  thebe: { base: "#766052", bright: "#a1846a", dark: "#51443c", accent: "#b18a6b" },
  adrastea: { base: "#68645e", bright: "#969087", dark: "#4c4a46", accent: "#aaa092" },
  metis: { base: "#777168", bright: "#a49a8c", dark: "#56534e", accent: "#b7a58e" },
  himalia: { base: "#817365", bright: "#b19c83", dark: "#5c5148", accent: "#c0a98a" },
  mimas: { base: "#c5c9c5", bright: "#edf0e9", dark: "#858a87", accent: "#d7d9d1" },
  hyperion: { base: "#8b6954", bright: "#b18a6d", dark: "#5d4b40", accent: "#c19a77" },
  phoebe: { base: "#66615b", bright: "#989087", dark: "#484641", accent: "#b1a18c" },
  janus: { base: "#aaa99f", bright: "#deddd3", dark: "#77766e", accent: "#c8c2b4" },
  epimetheus: { base: "#9e9b91", bright: "#d6d3c9", dark: "#706e67", accent: "#c1b9aa" },
  helene: { base: "#c4c9c3", bright: "#eff1e9", dark: "#8d9690", accent: "#d8ded8" },
  atlas: { base: "#8d7865", bright: "#b49a7d", dark: "#625347", accent: "#c0a181" },
  prometheus: { base: "#8a7562", bright: "#b49a7e", dark: "#625347", accent: "#c2a17e" },
  pandora: { base: "#82776b", bright: "#b0a18d", dark: "#5d554d", accent: "#c0ad93" },
  pan: { base: "#92765e", bright: "#b99a79", dark: "#685342", accent: "#c4a17c" },
  naiad: { base: "#777a79", bright: "#a7b0ac", dark: "#515856", accent: "#c0c7c0" },
  thalassa: { base: "#858782", bright: "#b8bdb4", dark: "#5c625f", accent: "#c9cec4" },
  despina: { base: "#777d7c", bright: "#aeb8b4", dark: "#505957", accent: "#c2cbc5" },
  galatea: { base: "#88877f", bright: "#b9b8ad", dark: "#5e605c", accent: "#cecabd" },
  larissa: { base: "#77736b", bright: "#aaa398", dark: "#514e49", accent: "#c0b5a4" },
  proteus: { base: "#716b63", bright: "#a39a8c", dark: "#4c4944", accent: "#b9aa96" },
  nereid: { base: "#b8b0a7", bright: "#e5ded4", dark: "#827b74", accent: "#d0b5a2" },
  charon: { base: "#a99b8e", bright: "#ded4c8", dark: "#75675f", accent: "#b98270" }
};

const SATELLITE_GEOLOGY_IDS = new Set([
  "moon", "phobos", "deimos", "io", "europa", "ganymede", "callisto", "titan",
  "enceladus", "triton", "miranda", "ariel", "umbriel", "titania", "oberon",
  "rhea", "dione", "tethys", "iapetus", "mercury", ...Object.keys(SMALL_MOON_PALETTES)
]);

export function applySurfacePassportColor(sample: SurfaceSample, passport?: SurfacePassport | null): SurfaceSample {
  if (!passport) return sample;
  const crust = passport.structure?.crust?.regions?.flatMap(region => region.layers ?? []) ?? [];
  const minerals = passport.structure?.materialComposition?.layers?.flatMap(layer => layer.mineralInventory ?? []) ?? [];
  const elements = [
    ...crust.flatMap(layer => layer.elementalMassFractions ?? []),
    ...(passport.structure?.materialComposition?.layers?.flatMap(layer => layer.elementalInventory ?? []) ?? [])
  ];
  const abundance = (names: string[]) => THREE.MathUtils.clamp(Math.max(
    minerals.filter(item => names.includes(item.mineral.toLowerCase())).reduce((sum,item)=>sum+item.massFractionOfSolid,0),
    elements.filter(item => names.includes(item.element.toLowerCase())).reduce((sum,item)=>sum+("massFraction" in item?item.massFraction:item.massFractionOfSolid),0)
  ),0,1);
  const iron=abundance(["iron","hematite","magnetite","fayalite"]);
  const carbon=abundance(["carbon","graphite","organic"]);
  const sulfur=abundance(["sulfur","sulphur","troilite","sulfide"]);
  const ice=abundance(["waterice","ice","h2o"]);
  const atmosphere=(passport.atmosphereProfile?.layers??[]).flatMap(layer=>layer.composition??[]);
  const methane=atmosphere.filter(item=>item.constituent.toLowerCase()==="methane").reduce((sum,item)=>sum+item.massFraction,0);
  const haze=atmosphere.filter(item=>item.constituent.toLowerCase()==="organichazes").reduce((sum,item)=>sum+item.massFraction,0);
  const tint:[number,number,number]=[
    0.94+iron*0.16+carbon*0.04,
    0.96+ice*0.12+sulfur*0.04,
    0.96+ice*0.16+methane*0.05
  ];
  const neutral=THREE.MathUtils.clamp((iron+carbon+sulfur+ice+methane+haze)*0.22,0,0.35);
  return { ...sample, color: [
    THREE.MathUtils.clamp(sample.color[0]*tint[0]*(1-neutral)+neutral*0.45,0,1),
    THREE.MathUtils.clamp(sample.color[1]*tint[1]*(1-neutral)+neutral*0.43,0,1),
    THREE.MathUtils.clamp(sample.color[2]*tint[2]*(1-neutral)+neutral*0.4,0,1)
  ] };
}

function compressSurfaceAlbedo(color:RGB):[number,number,number]{
  // Palette values are already linear-light THREE.Color channels. Pulling dark
  // ocean colors toward a grey pivot destroys saturation and makes Earth look
  // chalky under scene lighting, so preserve the authored albedo unchanged.
  return [
    THREE.MathUtils.clamp(color[0],0,1),
    THREE.MathUtils.clamp(color[1],0,1),
    THREE.MathUtils.clamp(color[2],0,1)
  ];
}

export function surfaceBumpScale(body: Pick<OrbitalBody, "id" | "massKg">): number {
  const id = body.id.toLowerCase();
  const profile: Record<string, number> = {
    earth: 0.0014, mars: 0.0022, mercury: 0.002, venus: 0.00035,
    moon: 0.0025, phobos: 0.005, deimos: 0.004, io: 0.0028,
    amalthea: 0.0032, thebe: 0.003, adrastea: 0.0035, metis: 0.0032, himalia: 0.0022,
    mimas: 0.0014, hyperion: 0.0034, phoebe: 0.0022, janus: 0.0018, epimetheus: 0.0019,
    helene: 0.0012, atlas: 0.0032, prometheus: 0.003, pandora: 0.0028, pan: 0.0034,
    naiad: 0.0026, thalassa: 0.0024, despina: 0.0023, galatea: 0.0022, larissa: 0.0025,
    proteus: 0.002, nereid: 0.0016, charon: 0.0014,
    europa: 0.0008, ganymede: 0.0011, callisto: 0.0015, titan: 0.00065,
    enceladus: 0.001, triton: 0.0012, pluto: 0.0012,
    jupiter: 0.00035, saturn: 0.0003, uranus: 0.00025, neptune: 0.0003,
    miranda: 0.0018, ariel: 0.0012, umbriel: 0.0013, titania: 0.001,
    oberon: 0.0011, rhea: 0.0012, dione: 0.0011, tethys: 0.0013, iapetus: 0.0015
  };
  return profile[id] ?? (body.massKg > 8e25 ? 0.0005 : 0.0014);
}

function mixColor(a: RGB, b: RGB, amount: number): [number, number, number] {
  const t = THREE.MathUtils.clamp(amount, 0, 1);
  return [
    THREE.MathUtils.lerp(a[0], b[0], t),
    THREE.MathUtils.lerp(a[1], b[1], t),
    THREE.MathUtils.lerp(a[2], b[2], t)
  ];
}

export interface SurfaceSample { color: [number, number, number]; height: number; }

export function sampleSurface(family: SurfaceFamily, bodyId: string, dx: number, dy: number, dz: number, seed: number, highResolutionDetail = false, latitudeHint?: number, longitudeHint?: number, passport?: SurfacePassport | null): SurfaceSample {
  const warp = noise3(dx * 1.7, dy * 1.7, dz * 1.7, seed + 17);
  const wx = dx + warp * 0.12, wy = dy + warp * 0.12, wz = dz + warp * 0.12;
  const broad = noise3(wx * 3.4, wy * 3.4, wz * 3.4, seed);
  const medium = noise3(dx * 15, dy * 15, dz * 15, seed + 71);
  const fine = noise3(dx * 62, dy * 62, dz * 62, seed + 149);
  // 256px fallback intentionally omits these bands. The streamed 4K/8K map
  // adds real micro-terrain instead of merely storing the same broad pattern
  // in a larger image.
  const micro = highResolutionDetail ? noise3(dx * 180, dy * 180, dz * 180, seed + 233) : 0;
  const ultraFine = highResolutionDetail ? noise3(dx * 420, dy * 420, dz * 420, seed + 317) : 0;
  const sinLat = dy;
  const latitude = latitudeHint ?? Math.asin(THREE.MathUtils.clamp(dy, -1, 1));
  const longitude = longitudeHint ?? Math.atan2(dz, dx);
  const id = bodyId;
  // Reuse the shared warped 3D octave fields so satellite-specific geology adds
  // only one crater field per pixel; the 4K/8K raster path stays computationally bounded.
  const gx = wx, gy = wy, gz = wz;
  const archetype = resolveSurfaceArchetype(family, id, seed, passport);
  const archetypeVariation = noise3(dx * 4.1, dy * 4.1, dz * 4.1, seed + 1877);
  const geologyBroad = broad * archetype.macroContrast + archetypeVariation * archetype.tectonicActivity * 0.12;
  const geologyMedium = medium * archetype.detailContrast;
  const geologyFine = fine * (0.9 + archetype.detailContrast * 0.1);
  const hasSatelliteGeology = SATELLITE_GEOLOGY_IDS.has(id) || family === "rocky" || family === "icy";
  // Impact populations follow a broad size distribution instead of one
  // repeated cellular frequency. Two independently seeded scales provide
  // occasional large basins plus smaller, less prominent impacts.
  // Three independent impact populations approximate a steep size distribution:
  // rare basin-forming events, regional craters and abundant small impacts.
  const basinImpact = hasSatelliteGeology ? cellularCrater3(gx * 1.9, gy * 1.9, gz * 1.9, seed + 1637) : null;
  const largeImpact = hasSatelliteGeology ? cellularCrater3(gx * 5.2, gy * 5.2, gz * 5.2, seed + 1649) : null;
  const smallImpact = hasSatelliteGeology ? cellularCrater3(gx * 13.8, gy * 13.8, gz * 13.8, seed + 1663) : null;
  const basinRadius = basinImpact ? (0.24 + basinImpact.variation * 0.42) * archetype.impactScale : 0;
  const largeImpactRadius = largeImpact ? (0.13 + largeImpact.variation * 0.30) * archetype.impactScale : 0;
  const smallImpactRadius = smallImpact ? (0.075 + smallImpact.variation * 0.20) * archetype.impactScale : 0;
  const basinRim = basinImpact ? Math.exp(-Math.pow((basinImpact.distance - basinRadius) / (basinRadius * 0.18), 2)) * 0.72 : 0;
  const largeImpactRim = largeImpact ? Math.exp(-Math.pow((largeImpact.distance - largeImpactRadius) / (largeImpactRadius * 0.16), 2)) * 0.78 : 0;
  const smallImpactRim = smallImpact ? Math.exp(-Math.pow((smallImpact.distance - smallImpactRadius) / (smallImpactRadius * 0.15), 2)) * 0.28 : 0;
  const craterRim = Math.max(basinRim, largeImpactRim, smallImpactRim) * archetype.impactVisibility;
  const craterBasin = Math.max(
    basinImpact ? smooth(THREE.MathUtils.clamp((basinRadius * 0.72 - basinImpact.distance) * 4.4, 0, 1)) : 0,
    largeImpact ? smooth(THREE.MathUtils.clamp((largeImpactRadius * 0.70 - largeImpact.distance) * 5.2, 0, 1)) * 0.62 * archetype.impactVisibility : 0,
    smallImpact ? smooth(THREE.MathUtils.clamp((smallImpactRadius * 0.68 - smallImpact.distance) * 6.0, 0, 1)) * 0.22 * archetype.impactVisibility : 0
  );
  const craterField = Math.max(
    basinImpact ? (1 - THREE.MathUtils.clamp(basinImpact.distance / Math.max(1e-6, basinRadius), 0, 1)) * 0.78 : 0,
    largeImpact ? (1 - THREE.MathUtils.clamp(largeImpact.distance / Math.max(1e-6, largeImpactRadius), 0, 1)) * 0.62 : 0,
    smallImpact ? (1 - THREE.MathUtils.clamp(smallImpact.distance / Math.max(1e-6, smallImpactRadius), 0, 1)) * 0.24 : 0
  );

  if (id === "earth") {
    const continent = broad * 0.78 + medium * 0.22 + micro * 0.025 + ultraFine * 0.01;
    const landMask = smooth(THREE.MathUtils.clamp((continent - 0.035) * 7.2 + 0.5 + micro * 0.07 + ultraFine * 0.025, 0, 1));
    const shelf = smooth(THREE.MathUtils.clamp((continent + 0.48) * 1.7, 0, 1));
    const ocean = mixColor(EARTH_TERRAIN.deepOcean, EARTH_TERRAIN.shelfOcean, shelf);
    const terrain = THREE.MathUtils.clamp(0.5 + broad * 0.72 + medium * 0.22 + fine * 0.12 + micro * 0.045 + ultraFine * 0.018, 0, 1);
    const vegetation = mixColor(EARTH_TERRAIN.lowland, EARTH_TERRAIN.temperate, smooth(terrain * 1.35));
    const highland = mixColor(EARTH_TERRAIN.highland, EARTH_TERRAIN.mountain, smooth((terrain - 0.55) * 2.1));
    const land = terrain < 0.55 ? vegetation : highland;
    const color: [number, number, number] = [
      THREE.MathUtils.lerp(ocean[0], land[0], landMask),
      THREE.MathUtils.lerp(ocean[1], land[1], landMask),
      THREE.MathUtils.lerp(ocean[2], land[2], landMask)
    ];
    const polarIce = smooth(THREE.MathUtils.clamp((Math.abs(sinLat) - 0.82) * 8, 0, 1));
    const finalColor = mixColor(color, EARTH_TERRAIN.ice, polarIce);
    const mountainRelief = smooth(THREE.MathUtils.clamp((fine * 0.55 + medium * 0.45 - 0.38) * 4, 0, 1));
    const height = THREE.MathUtils.clamp(0.34 + landMask * (0.32 + terrain * 0.2 + mountainRelief * 0.14) + micro * 0.018 + ultraFine * 0.008, 0, 1);
    return { color: finalColor, height };
  }

  if (id === "mars") {
    const regionalHeight = broad * 0.68 + medium * 0.32 + micro * 0.045 + ultraFine * 0.02;
    const terrain = THREE.MathUtils.clamp(0.5 + regionalHeight * 0.72 + fine * 0.12 + micro * 0.035 + ultraFine * 0.012, 0, 1);
    const lowToMid = mixColor(MARS_TERRAIN.lowland, MARS_TERRAIN.midland, smooth(terrain * 1.5));
    const midToHigh = mixColor(MARS_TERRAIN.midland, MARS_TERRAIN.highland, smooth((terrain - 0.45) * 1.8));
    const base = terrain < 0.45 ? lowToMid : midToHigh;
    const basaltMask = smooth(THREE.MathUtils.clamp((-medium - 0.25) * 3.2, 0, 1)) * 0.52;
    const colorWithBasalt = mixColor(base, MARS_TERRAIN.basalt, basaltMask);
    const dustVariation = smooth(THREE.MathUtils.clamp((fine + 0.4) * 1.5, 0, 1)) * 0.16;
    const dusty = mixColor(colorWithBasalt, MARS_TERRAIN.dust, dustVariation);
    const polarIce = smooth(THREE.MathUtils.clamp((Math.abs(sinLat) - 0.91) * 18, 0, 1));
    const finalColor = mixColor(dusty, MARS_TERRAIN.ice, polarIce);
    const crateredRelief = 1 - Math.abs(fine);
    const height = THREE.MathUtils.clamp(0.42 + regionalHeight * 0.3 + crateredRelief * 0.12 + micro * 0.018 + ultraFine * 0.008, 0, 1);
    return { color: finalColor, height };
  }


  // Body-specific geology: shared family classification is only a fallback.
  // These deterministic material fields keep moons visually distinct even at 256 px.
  if (id === "io") {
    const warped=domainWarp3D(dx,dy,dz,seed+1701,0.105,3.2);
    const macro=fbm(warped[0]*3.7,warped[1]*3.7,warped[2]*3.7,seed+1703,5);
    const provinces=fbm(warped[0]*9.5,warped[1]*9.5,warped[2]*9.5,seed+1709,4);
    const flows=ridgedFbm(warped[0]*14,warped[1]*14,warped[2]*14,seed+1717,4);
    const mottling=fbm(warped[0]*31,warped[1]*31,warped[2]*31,seed+1721,3);
    const sulfur=toRgb("#d8bd42");
    const paleSulfur=toRgb("#eadb91");
    const orangeSulfur=toRgb("#c88742");
    const redDeposits=toRgb("#a94f3c");
    const sulfurDioxide=toRgb("#eee9dc");
    const silicate=toRgb("#77695a");
    const brightPlains=smooth(THREE.MathUtils.clamp(0.52+macro*0.78+provinces*0.24,0,1));
    const volcanicProvince=smooth(THREE.MathUtils.clamp((provinces+macro*0.34-0.12)*2.0,0,1));
    const lavaChannels=smooth(THREE.MathUtils.clamp((flows-0.61)*3.2,0,1))*0.38;
    const frost=smooth(THREE.MathUtils.clamp((mottling+macro*0.18-0.48)*2.5,0,1))*0.42;
    const redSulfurMask=smooth(THREE.MathUtils.clamp((fbm(warped[0]*6.2,warped[1]*6.2,warped[2]*6.2,seed+1729,3)+provinces*0.2-0.28)*2.7,0,1))*0.58;
    let color=mixColor(sulfur,paleSulfur,brightPlains*0.72);
    color=mixColor(color,orangeSulfur,volcanicProvince*0.32+lavaChannels*0.35);
    color=mixColor(color,redDeposits,redSulfurMask);
    color=mixColor(color,sulfurDioxide,frost);
    color=mixColor(color,silicate,lavaChannels*0.22);
    const relief=flows*0.72+Math.abs(mottling)*0.16+volcanicProvince*0.12;
    return {color,height:THREE.MathUtils.clamp(0.48+macro*0.075+relief*0.095+lavaChannels*0.045,0,1)};
  }

  if (id === "europa") {
    const warped=domainWarp3D(dx,dy,dz,seed+1801,0.095,4.1);
    const macro=fbm(warped[0]*4.2,warped[1]*4.2,warped[2]*4.2,seed+1807,5);
    const provinces=fbm(warped[0]*10.5,warped[1]*10.5,warped[2]*10.5,seed+1811,4);
    const fractured=ridgedFbm(warped[0]*17,warped[1]*17,warped[2]*17,seed+1817,4);
    const micro=fbm(warped[0]*39,warped[1]*39,warped[2]*39,seed+1823,3);
    const secondary=ridgedFbm(warped[0]*34,warped[1]*34,warped[2]*34,seed+1829,3);
    const cleanIce=toRgb("#e4eeeb");
    const blueIce=toRgb("#a8cbd5");
    const deepIce=toRgb("#779eaa");
    const warmSalts=toRgb("#c49a7d");
    const paleSalts=toRgb("#e2c9ad");
    const darkFracture=toRgb("#66828a");
    const mottled=smooth(THREE.MathUtils.clamp(0.5+macro*0.72+provinces*0.2,0,1));
    const chaos=smooth(THREE.MathUtils.clamp((provinces+macro*0.32-0.08)*1.9,0,1));
    const primaryCracks=smooth(THREE.MathUtils.clamp((fractured-0.64)*3.1,0,1))*0.62;
    const secondaryCracks=smooth(THREE.MathUtils.clamp((secondary-0.69)*3.8,0,1))*0.32;
    const salts=smooth(THREE.MathUtils.clamp((micro+provinces*0.22-0.22)*2.4,0,1))*0.38;
    let color=mixColor(cleanIce,blueIce,mottled*0.52);
    color=mixColor(color,deepIce,chaos*0.24);
    color=mixColor(color,warmSalts,primaryCracks*0.38+secondaryCracks*0.18);
    color=mixColor(color,paleSalts,salts*0.3);
    color=mixColor(color,darkFracture,primaryCracks*0.22+secondaryCracks*0.12);
    const relief=macro*0.45+provinces*0.18+primaryCracks*0.72+secondaryCracks*0.24+micro*0.12;
    return {color,height:THREE.MathUtils.clamp(0.62+relief*0.075,0,1)};
  }

  if (id === "ganymede") {
    const brightWaterIce = toRgb("#dce5e1");
    const ancientTerrain = toRgb("#858781");
    const darkAncientTerrain = toRgb("#686b68");
    const groovedIce = toRgb("#aabbb8");
    const ancientMask = smooth(THREE.MathUtils.clamp((geologyBroad * 0.72 - geologyMedium * 0.28 + 0.02) * 1.55, 0, 1));
    const grooveField = Math.abs(noise3(gx * 12, gy * 12, gz * 12, seed + 503));
    const grooves = smooth(THREE.MathUtils.clamp((0.43 - grooveField) * 4.2, 0, 1)) * smooth(THREE.MathUtils.clamp((geologyMedium + 0.2) * 1.8, 0, 1));
    const fracturedBlocks = smooth(THREE.MathUtils.clamp((geologyFine + geologyMedium * 0.35 - 0.28) * 2.8, 0, 1));
    let color = mixColor(brightWaterIce, ancientTerrain, ancientMask * 0.72);
    color = mixColor(color, darkAncientTerrain, ancientMask * 0.18);
    color = mixColor(color, groovedIce, grooves * 0.42);
    color = mixColor(color, toRgb("#c7d5d0"), fracturedBlocks * 0.18);
    return { color, height: THREE.MathUtils.clamp(0.54 + geologyBroad * 0.1 + grooves * 0.105 + fracturedBlocks * 0.035 + geologyFine * 0.025, 0, 1) };
  }

  if (id === "callisto") {
    const charcoalIce = toRgb("#625d56");
    const dustyIce = toRgb("#89857c");
    const brightEjecta = toRgb("#c8c5b9");
    const oldImpactTerrain = toRgb("#77736b");
    const craterDensity = smooth(THREE.MathUtils.clamp((craterField + geologyMedium * 0.16 - 0.08) * 1.7, 0, 1));
    const ejecta = smooth(THREE.MathUtils.clamp((geologyFine * 0.62 + geologyMedium * 0.38 - 0.22) * 2.6, 0, 1));
    let color = mixColor(charcoalIce, dustyIce, smooth(THREE.MathUtils.clamp(0.48 + geologyBroad * 0.58, 0, 1)) * 0.82);
    color = mixColor(color, oldImpactTerrain, craterDensity * 0.18);
    color = mixColor(color, brightEjecta, craterRim * 0.34 + ejecta * 0.16);
    return { color, height: THREE.MathUtils.clamp(0.51 + geologyBroad * 0.085 + craterRim * 0.095 + craterBasin * 0.035 + geologyFine * 0.025, 0, 1) };
  }

  if (id === "titan") {
    const tholin = toRgb("#b56b36");
    const brightTerrain = toRgb("#d39a5b");
    const darkDunes = toRgb("#78533b");
    const icyHighlands = toRgb("#e2c58f");
    const methaneLake = toRgb("#51463a");
    const duneField = noise3((gx + gy * 0.42) * 23, (gy - gz * 0.3) * 8, (gz + gx * 0.2) * 23, seed + 701);
    const dunes = smooth(THREE.MathUtils.clamp((0.12 - Math.abs(duneField)) * 4.5, 0, 1)) * 0.46;
    const highland = smooth(THREE.MathUtils.clamp((geologyBroad + geologyMedium * 0.32 - 0.12) * 1.8, 0, 1)) * 0.38;
    const polar = smooth(THREE.MathUtils.clamp((Math.abs(sinLat) - 0.72) * 5.2, 0, 1));
    const lakeMask = smooth(THREE.MathUtils.clamp((geologyBroad * 0.62 + geologyMedium * 0.38 - 0.4) * 3.2, 0, 1)) * polar;
    let color = mixColor(tholin, brightTerrain, smooth(THREE.MathUtils.clamp(0.5 + geologyBroad * 0.55 + geologyFine * 0.12, 0, 1)) * 0.56);
    color = mixColor(color, darkDunes, dunes);
    color = mixColor(color, icyHighlands, highland);
    color = mixColor(color, methaneLake, lakeMask * 0.46);
    return { color, height: THREE.MathUtils.clamp(0.5 + geologyBroad * 0.12 + dunes * 0.045 + highland * 0.075 + geologyFine * 0.018, 0, 1) };
  }

  if (id === "enceladus") {
    const cleanIce = toRgb("#eef3f2");
    const blueIce = toRgb("#a8d0dc");
    const fracturedIce = toRgb("#5d9eae");
    const south = smooth(THREE.MathUtils.clamp((-sinLat - 0.55) * 3.5, 0, 1));
    const tigerField = Math.abs(noise3((gx + gy * 0.22) * 15, (gy - 0.35) * 39, (gz - gx * 0.18) * 15, seed + 733));
    const stripes = smooth(THREE.MathUtils.clamp((0.24 - tigerField) * 5.2, 0, 1)) * south;
    const fracturedPlains = smooth(THREE.MathUtils.clamp((geologyBroad * 0.65 + geologyFine * 0.35 + 0.05) * 1.6, 0, 1));
    let color = mixColor(cleanIce, blueIce, smooth(THREE.MathUtils.clamp(0.5 + geologyBroad * 0.55, 0, 1)) * 0.3);
    color = mixColor(color, toRgb("#83b9c5"), fracturedPlains * 0.12);
    color = mixColor(color, fracturedIce, stripes * 0.62);
    return { color, height: THREE.MathUtils.clamp(0.68 + geologyBroad * 0.055 + stripes * 0.11 + fracturedPlains * 0.025 + geologyFine * 0.018, 0, 1) };
  }

  if (id === "triton") {
    const nitrogen = toRgb("#d9ccc5");
    const pinkFrost = toRgb("#c99d91");
    const brownDeposits = toRgb("#80685e");
    const brightFrost = toRgb("#e9ded6");
    const volatileFrost = smooth(THREE.MathUtils.clamp((geologyBroad + geologyMedium * 0.28 + 0.1) * 1.7, 0, 1));
    const plumeField = noise3(gx * 11, gy * 4.5, gz * 11, seed + 811);
    const plumeStreaks = smooth(THREE.MathUtils.clamp((plumeField - 0.38) * 2.8, 0, 1));
    let color = mixColor(nitrogen, pinkFrost, volatileFrost * 0.42);
    color = mixColor(color, brightFrost, smooth(THREE.MathUtils.clamp((geologyFine + 0.18) * 1.8, 0, 1)) * 0.14);
    color = mixColor(color, brownDeposits, plumeStreaks * 0.24);
    return { color, height: THREE.MathUtils.clamp(0.58 + geologyBroad * 0.09 + plumeStreaks * 0.035 + geologyFine * 0.02, 0, 1) };
  }

  if (id === "moon") {
    const macro=fbm(dx*3.4,dy*3.4,dz*3.4,seed+1901,5);
    const highlands=fbm(dx*9.2,dy*9.2,dz*9.2,seed+1907,4);
    const mineral=fbm(dx*27,dy*27,dz*27,seed+1913,3);
    const basinCrater=cellularCrater3(dx*1.75,dy*1.75,dz*1.75,seed+1917);
    const largeCrater=cellularCrater3(dx*4.6,dy*4.6,dz*4.6,seed+1921);
    const smallCrater=cellularCrater3(dx*12.8,dy*12.8,dz*12.8,seed+1931);
    // A steep impact-size distribution: very rare giant basins, varied regional
    // craters and smaller degraded impacts. Radius variation is sampled at the
    // crater-cell scale, not as an almost constant planetary-wide value.
    const basinRadius=0.24+basinCrater.variation*0.46;
    const largeRadius=0.12+largeCrater.variation*0.31;
    const smallRadius=0.065+smallCrater.variation*0.22;
    const basinRim=Math.exp(-Math.pow((basinCrater.distance-basinRadius)/(basinRadius*0.19),2))*0.72;
    const largeRim=Math.exp(-Math.pow((largeCrater.distance-largeRadius)/(largeRadius*0.16),2))*0.76;
    const smallRim=Math.exp(-Math.pow((smallCrater.distance-smallRadius)/(smallRadius*0.15),2))*0.27;
    const basinBowl=smooth(THREE.MathUtils.clamp((basinRadius*0.72-basinCrater.distance)*4.2,0,1));
    const largeBasin=smooth(THREE.MathUtils.clamp((largeRadius*0.7-largeCrater.distance)*5.0,0,1));
    const smallBasin=smooth(THREE.MathUtils.clamp((smallRadius*0.68-smallCrater.distance)*5.8,0,1))*0.24;
    const ejecta=Math.exp(-Math.pow((basinCrater.distance-basinRadius*1.38)/(basinRadius*0.62),2))*0.19+
      Math.exp(-Math.pow((largeCrater.distance-largeRadius*1.44)/(largeRadius*0.60),2))*0.16+
      Math.exp(-Math.pow((smallCrater.distance-smallRadius*1.48)/(smallRadius*0.56),2))*0.07;
    const impactWear=smooth(THREE.MathUtils.clamp(0.48+macro*0.42+highlands*0.18,0,1));
    const craterRim=Math.max(basinRim,largeRim,smallRim)*impactWear;
    const maria=Math.max(
      sphericalPatch(dx,dy,dz,-0.38,0.22,0.9,0.79,7.5),
      sphericalPatch(dx,dy,dz,-0.68,-0.08,0.72,0.84,8.5),
      sphericalPatch(dx,dy,dz,0.18,0.43,0.88,0.88,9.0),
      sphericalPatch(dx,dy,dz,0.66,0.28,0.69,0.91,10.0),
      sphericalPatch(dx,dy,dz,-0.02,-0.48,0.88,0.92,10.0)
    );
    const highlandColor=toRgb("#b7b2a7");
    const brightAnorthosite=toRgb("#e0dbcf");
    const oldHighland=toRgb("#928f87");
    const mareBasalt=toRgb("#777a75");
    const ejectaColor=toRgb("#e9e3d6");
    const mineralTone=toRgb("#a99c89");
    let color=mixColor(oldHighland,highlandColor,smooth(THREE.MathUtils.clamp(0.48+macro*0.7+highlands*0.2,0,1)));
    color=mixColor(color,brightAnorthosite,smooth(THREE.MathUtils.clamp((highlands+mineral*0.24-0.16)*2.1,0,1))*0.32);
    color=mixColor(color,mineralTone,smooth(THREE.MathUtils.clamp((mineral+0.2)*1.8,0,1))*0.18);
    color=mixColor(color,mareBasalt,maria*0.78);
    color=mixColor(color,ejectaColor,THREE.MathUtils.clamp(largeRim*0.44+smallRim*0.28+ejecta,0,0.72));
    const height=THREE.MathUtils.clamp(0.51+macro*0.045+highlands*0.035+basinRim*0.105*impactWear+largeRim*0.085*impactWear+smallRim*0.035*impactWear-basinBowl*0.105-largeBasin*0.055-smallBasin*0.018+ejecta*0.045,0,1);
    return {color,height};
  }

  if (id === "phobos" || id === "deimos" || id === "mercury") {
    const base=id==="phobos"?toRgb("#685548"):id==="deimos"?toRgb("#887765"):toRgb("#827b72");
    const bright=id==="phobos"?toRgb("#a98d72"):toRgb("#b2a08a");
    const basalt=id==="phobos"?toRgb("#59483d"):toRgb("#62584d");
    const ejecta=smooth(THREE.MathUtils.clamp((craterRim*0.8+geologyFine*0.2-0.18)*2.4,0,1));
    const mare=smooth(THREE.MathUtils.clamp((-geologyBroad*0.7-geologyMedium*0.3-0.16)*2.4,0,1))*0.16;
    const oldTerrain=smooth(THREE.MathUtils.clamp((geologyBroad+geologyMedium*0.3-0.18)*1.7,0,1));
    let color=mixColor(base,bright,ejecta*0.42);
    color=mixColor(color,basalt,mare);
    color=mixColor(color,toRgb("#967f69"),oldTerrain*0.22);
    return {color,height:THREE.MathUtils.clamp(0.5+geologyBroad*0.075+craterRim*0.085+craterBasin*0.025+geologyFine*0.025,0,1)};
  }

  if (id === "jupiter") {
    const latitudeBand = Math.sin(latitude * 43 + broad * 0.72 + medium * 0.18);
    const lightBands = toRgb("#e7d3b2");
    const ochreBands = toRgb("#b7835d");
    const darkBands = toRgb("#76513f");
    const rust = toRgb("#a94f38");
    const cream = toRgb("#f0e4cd");
    const bandMix = smooth(THREE.MathUtils.clamp(0.5 + latitudeBand * 0.48, 0, 1));
    let color = mixColor(darkBands, ochreBands, bandMix);
    color = mixColor(color, lightBands, smooth(THREE.MathUtils.clamp(0.46 + latitudeBand * 0.42, 0, 1)) * 0.82);
    const deltaLongitude = Math.atan2(Math.sin(longitude - 1.35), Math.cos(longitude - 1.35));
    const spotDistance = Math.sqrt((deltaLongitude * 0.9) ** 2 + ((latitude + 0.13) * 1.35) ** 2);
    const greatRedSpot = 1 - smooth(THREE.MathUtils.clamp((spotDistance - 0.075) * 9, 0, 1));
    const stormTexture = noise3(dx * 24, dy * 24, dz * 24, seed + 1201) * 0.16;
    color = mixColor(color, rust, greatRedSpot * (0.72 + stormTexture));
    color = mixColor(color, cream, smooth(THREE.MathUtils.clamp((fine + 0.42) * 1.8, 0, 1)) * 0.16);
    return { color, height: THREE.MathUtils.clamp(0.5 + latitudeBand * 0.06 + broad * 0.05 + greatRedSpot * 0.02, 0, 1) };
  }

  if (id === "saturn") {
    const bands = Math.sin(latitude * 28 + broad * 0.46 + medium * 0.14);
    const paleGold = toRgb("#d8c39b");
    const cream = toRgb("#eee0bf");
    const mutedGold = toRgb("#ad9875");
    const brown = toRgb("#89745c");
    const bandBlend = smooth(THREE.MathUtils.clamp(0.5 + bands * 0.42, 0, 1));
    let color = mixColor(mutedGold, paleGold, bandBlend);
    color = mixColor(color, cream, smooth(THREE.MathUtils.clamp(0.48 + bands * 0.44, 0, 1)) * 0.72);
    color = mixColor(color, brown, smooth(THREE.MathUtils.clamp((-bands - 0.55) * 1.5, 0, 1)) * 0.35);
    const polarHexagon = smooth(THREE.MathUtils.clamp((Math.abs(latitude) - 1.12) * 9, 0, 1)) *
      smooth(THREE.MathUtils.clamp((Math.cos(longitude * 6 + 0.25) - 0.15) * 2.2, 0, 1));
    color = mixColor(color, toRgb("#a68e6c"), polarHexagon * 0.32);
    return { color, height: THREE.MathUtils.clamp(0.5 + bands * 0.035 + broad * 0.025, 0, 1) };
  }

  if (id === "uranus") {
    const bands = Math.sin(latitude * 16 + broad * 0.28 + medium * 0.1);
    const cyan = toRgb("#83c4ca");
    const pale = toRgb("#c1e0df");
    const blue = toRgb("#579aa8");
    let color = mixColor(blue, cyan, smooth(THREE.MathUtils.clamp(0.52 + bands * 0.28, 0, 1)));
    color = mixColor(color, pale, smooth(THREE.MathUtils.clamp((Math.abs(latitude) - 0.82) * 2.6, 0, 1)) * 0.42);
    return { color, height: THREE.MathUtils.clamp(0.5 + bands * 0.018 + broad * 0.018, 0, 1) };
  }

  if (id === "neptune") {
    const bands = Math.sin(latitude * 24 + broad * 0.62 + medium * 0.16);
    const deepBlue = toRgb("#174c91");
    const blue = toRgb("#286fb5");
    const cyan = toRgb("#6db8d2");
    const white = toRgb("#d8e8e8");
    const darkVortex = toRgb("#102d59");
    let color = mixColor(deepBlue, blue, smooth(THREE.MathUtils.clamp(0.5 + bands * 0.5, 0, 1)));
    color = mixColor(color, cyan, smooth(THREE.MathUtils.clamp((bands - 0.34) * 2.2, 0, 1)) * 0.42);
    const vortexDistance = Math.sqrt((Math.atan2(Math.sin(longitude - 2.1), Math.cos(longitude - 2.1)) * 0.9) ** 2 + ((latitude + 0.18) * 1.2) ** 2);
    const vortex = 1 - smooth(THREE.MathUtils.clamp((vortexDistance - 0.09) * 8, 0, 1));
    const clouds = smooth(THREE.MathUtils.clamp((fine + 0.45) * 2.2, 0, 1)) * 0.24;
    color = mixColor(color, darkVortex, vortex * 0.86);
    color = mixColor(color, white, clouds);
    return { color, height: THREE.MathUtils.clamp(0.5 + bands * 0.035 + vortex * 0.025 + clouds * 0.03, 0, 1) };
  }

  if (id === "pluto") {
    const nitrogenIce = toRgb("#c9b7a5");
    const methaneIce = toRgb("#e2d2bf");
    const tholin = toRgb("#805b4d");
    const darkRegion = toRgb("#493a34");
    const brightHeart = toRgb("#e7d8c5");
    const terrain = smooth(THREE.MathUtils.clamp(0.5 + broad * 0.52 + medium * 0.22, 0, 1));
    let color = mixColor(nitrogenIce, methaneIce, terrain * 0.62);
    color = mixColor(color, tholin, smooth(THREE.MathUtils.clamp((broad + 0.05) * 1.7, 0, 1)) * 0.58);
    const heart = Math.exp(-((Math.atan2(Math.sin(longitude - 0.45), Math.cos(longitude - 0.45)) / 0.55) ** 2 + ((latitude + 0.08) / 0.34) ** 2));
    color = mixColor(color, brightHeart, heart * 0.82);
    const darkCthulhu = smooth(THREE.MathUtils.clamp((noise3(dx * 3.2, dy * 3.2, dz * 3.2, seed + 1301) - 0.22) * 2.8, 0, 1));
    color = mixColor(color, darkRegion, darkCthulhu * 0.48);
    return { color, height: THREE.MathUtils.clamp(0.52 + broad * 0.1 + heart * 0.05 + fine * 0.02, 0, 1) };
  }

  if (id === "venus") {
    const cloud = toRgb("#d7b77d");
    const ochre = toRgb("#a87843");
    const bright = toRgb("#ead7a8");
    const cloudBands = Math.sin(latitude * 22 + broad * 0.8 + medium * 0.2);
    let color = mixColor(ochre, cloud, smooth(THREE.MathUtils.clamp(0.5 + cloudBands * 0.38 + broad * 0.12, 0, 1)));
    color = mixColor(color, bright, smooth(THREE.MathUtils.clamp((fine + 0.35) * 1.5, 0, 1)) * 0.18);
    return { color, height: THREE.MathUtils.clamp(0.5 + broad * 0.08 + medium * 0.04, 0, 1) };
  }

  if (id === "miranda" || id === "ariel" || id === "umbriel" || id === "titania" || id === "oberon" || id === "rhea" || id === "dione" || id === "tethys" || id === "iapetus") {
    const icy = toRgb(id === "umbriel" ? "#77736e" : id === "iapetus" ? "#82796d" : id === "miranda" ? "#b8c8c7" : "#cbd8d5");
    const brightIce = toRgb(id === "iapetus" ? "#e6e0d4" : "#edf1ec");
    const darkMaterial = toRgb(id === "iapetus" ? "#514239" : id === "umbriel" ? "#625d58" : "#8b8980");
    const faultField = Math.abs(noise3(gx * (id === "miranda" ? 18 : 11), gy * 13, gz * 11, seed + 977));
    const fault = smooth(THREE.MathUtils.clamp((0.34 - faultField) * 4.8, 0, 1));
    const darkTerrain = smooth(THREE.MathUtils.clamp((geologyBroad * 0.72 + geologyMedium * 0.28 - 0.18) * 1.9, 0, 1));
    const brightTerrain = smooth(THREE.MathUtils.clamp((geologyFine + geologyMedium * 0.35 - 0.22) * 2.3, 0, 1));
    let color = mixColor(icy, brightIce, fault * 0.34 + brightTerrain * 0.12);
    color = mixColor(color, darkMaterial, darkTerrain * (id === "iapetus" ? 0.34 : id === "umbriel" ? 0.2 : 0.1));
    return { color, height: THREE.MathUtils.clamp(0.55 + geologyBroad * 0.075 + fault * 0.075 + brightTerrain * 0.025 + geologyFine * 0.02, 0, 1) };
  }

  const compactMoonPalette = SMALL_MOON_PALETTES[id];
  if (compactMoonPalette) {
    const base = toRgb(compactMoonPalette.base);
    const bright = toRgb(compactMoonPalette.bright);
    const dark = toRgb(compactMoonPalette.dark);
    const accent = toRgb(compactMoonPalette.accent);
    const craterEjecta = smooth(THREE.MathUtils.clamp((craterRim * 0.72 + geologyFine * 0.28 - 0.12) * 2.5, 0, 1));
    const broadMaterial = smooth(THREE.MathUtils.clamp(0.5 + geologyBroad * 0.72 + geologyMedium * 0.18, 0, 1));
    const darkBasins = smooth(THREE.MathUtils.clamp((geologyBroad * 0.62 - geologyMedium * 0.38 + 0.12) * 1.8, 0, 1));
    const brightRegolith = smooth(THREE.MathUtils.clamp((geologyFine * 0.62 + geologyMedium * 0.38 - 0.18) * 2.4, 0, 1));
    let color = mixColor(base, bright, craterEjecta * 0.34 + brightRegolith * 0.12);
    color = mixColor(color, dark, darkBasins * (id === "mimas" || id === "helene" ? 0.12 : 0.2));
    color = mixColor(color, accent, broadMaterial * 0.18);
    // Mimas and Hyperion retain pronounced impact-scarred relief; ring shepherds
    // receive a subtler, rougher terrain profile rather than regular equatorial lines.
    const reliefFactor = id === "mimas" || id === "hyperion" || id === "phoebe" ? 0.13 : 0.085;
    const height = THREE.MathUtils.clamp(0.5 + geologyBroad * 0.075 + craterRim * reliefFactor + craterBasin * 0.035 + geologyFine * 0.025, 0, 1);
    return { color, height };
  }

  const gas = family === "gas-giant" || family === "ice-giant";
  let elevation = broad * 0.58 + medium * 0.27 + fine * 0.15;
  if (gas) {
    const bandFrequency = family === "gas-giant" ? 31 : 17;
    const band = Math.sin(latitude * bandFrequency + broad * 0.42 + medium * 0.12);
    elevation = band * 0.86 + broad * 0.1 + medium * 0.04;
  }
  elevation += micro * 0.075 + ultraFine * 0.03;
  const palette = PALETTE_RGB[family];
  const t = THREE.MathUtils.clamp(0.5 + elevation * (gas ? 0.48 : 1.08), 0, 1);
  const blend = t < 0.5 ? t * 2 : (t - 0.5) * 2;
  let color = mixColor(palette.low, palette.mid, t < 0.5 ? blend : 1);
  if (t >= 0.5) color = mixColor(palette.mid, palette.high, blend);
  if ((family === "icy" || family === "ice-giant") && Math.abs(sinLat) > 0.7) {
    color = mixColor(color, palette.high, Math.pow(Math.abs(sinLat), 10) * 0.28);
  }
  // Generic solid worlds (including procedurally generated planets) receive
  // the same scale-aware impact population. Gas/ice giants stay atmospheric:
  // their banding and storms are not overlaid with exposed-surface craters.
  const genericImpact = hasSatelliteGeology && !gas;
  if (genericImpact) {
    color = mixColor(color, palette.high, craterRim * 0.22);
    color = mixColor(color, palette.low, craterBasin * 0.1);
  }
  const genericHeight = 0.5 + elevation * 0.32 +
    (genericImpact ? craterRim * 0.045 - craterBasin * 0.022 : 0);
  return { color, height: THREE.MathUtils.clamp(genericHeight, 0, 1) };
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

function makeSurfaceTexture(family: SurfaceFamily, bodyId: string, seed: number, size: number, passport?: SurfacePassport | null): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = Math.max(2, Math.floor(size / 2));
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Canvas 2D context is unavailable for procedural surface generation.");
  const image = context.createImageData(canvas.width, canvas.height);
  const height = canvas.height;
  const normalizedBodyId = bodyId.toLowerCase();
  for (let y = 0; y < height; y++) {
    const latitude = equirectangularLatitudeAt(y, height);
    const cosLat = Math.cos(latitude), sinLat = Math.sin(latitude);
    for (let x = 0; x < canvas.width; x++) {
      const longitude = equirectangularLongitudeAt(x, canvas.width);
      const sample = applySurfacePassportColor(sampleSurface(family, normalizedBodyId, cosLat * Math.cos(longitude), sinLat, cosLat * Math.sin(longitude), seed, false, latitude, longitude, passport), passport);
      const albedo=compressSurfaceAlbedo(sample.color);
      const index = (y * canvas.width + x) * 4;
      image.data[index] = Math.round(albedo[0] * 255);
      image.data[index + 1] = Math.round(albedo[1] * 255);
      image.data[index + 2] = Math.round(albedo[2] * 255);
      image.data[index + 3] = 255;
    }
  }
  context.putImageData(image, 0, 0);
  return makeCanvasTexture(canvas, true);
}

/**
 * Builds a high-detail spherical albedo map.
 * Sampling 3D noise on the unit sphere avoids stretched and tiled terrain.
 */
interface DetailedSurfaceTextures {
  color: THREE.CanvasTexture;
  height: THREE.CanvasTexture;
}

interface SurfaceRasterWorkerChunk { type: "chunk"; id: number; startRow: number; rows: number; color: ArrayBuffer; height: ArrayBuffer; }
interface SurfaceRasterWorkerDone { type: "done"; id: number; }
interface SurfaceRasterWorkerFailure { type: "error"; id: number; error: string; }
class SurfaceRasterWorkerError extends Error {
  constructor(message: string, readonly completedRows: number) { super(message); this.name = "SurfaceRasterWorkerError"; }
}
let nextSurfaceRasterWorkerId = 0;

async function rasterizeSurfaceRowsInWorker(
  body: OrbitalBody, resolution: number, seedNamespace: string, startRow: number,
  context: CanvasRenderingContext2D, heightContext: CanvasRenderingContext2D,
  width: number, height: number, signal: AbortSignal | undefined,
  onProgress: ((progress: SurfaceGenerationProgress) => void) | undefined,
  saveCheckpoint: (completedRows: number) => Promise<void>, onPause: boolean
): Promise<number> {
  const id = ++nextSurfaceRasterWorkerId;
  const worker = new Worker(new URL("./surface-raster.worker.ts", import.meta.url), { type: "module" });
  return new Promise<number>((resolve, reject) => {
    let completedRows = startRow;
    let settled = false;
    let aborting = false;
    const cleanup = () => { signal?.removeEventListener("abort", abort); worker.terminate(); };
    const finish = (callback: () => void) => { if (settled) return; settled = true; cleanup(); callback(); };
    const abort = () => {
      if (settled || aborting) return;
      aborting = true;
      worker.terminate();
      void saveCheckpoint(completedRows).then(
        () => finish(() => reject(new DOMException("Surface generation paused.", "AbortError"))),
        error => finish(() => reject(error))
      );
    };
    if (signal?.aborted) { abort(); return; }
    signal?.addEventListener("abort", abort, { once: true });
    worker.onerror = event => finish(() => reject(new SurfaceRasterWorkerError(event.message || "Surface raster worker crashed.", completedRows)));
    worker.onmessage = async (event: MessageEvent<SurfaceRasterWorkerChunk | SurfaceRasterWorkerDone | SurfaceRasterWorkerFailure>) => {
      if (settled || aborting || event.data.id !== id) return;
      const message = event.data;
      if (message.type === "error") { finish(() => reject(new SurfaceRasterWorkerError(message.error, completedRows))); return; }
      if (message.type === "done") { finish(() => resolve(completedRows)); return; }
      try {
        const colorImage = context.createImageData(width, message.rows);
        colorImage.data.set(new Uint8ClampedArray(message.color));
        context.putImageData(colorImage, 0, message.startRow);
        const heightImage = heightContext.createImageData(width, message.rows);
        heightImage.data.set(new Uint8ClampedArray(message.height));
        heightContext.putImageData(heightImage, 0, message.startRow);
        completedRows = message.startRow + message.rows;
        if (completedRows % 32 === 0 || completedRows === height) onProgress?.({ phase: "rasterize", completed: completedRows, total: height });
        if (onPause && completedRows % 512 === 0) await saveCheckpoint(completedRows);
        if (!settled && !aborting) worker.postMessage({ type: "ack", id });
      } catch (error) {
        finish(() => reject(new SurfaceRasterWorkerError(error instanceof Error ? error.message : String(error), completedRows)));
      }
    };
    worker.postMessage({ type: "generate", id, body: { id: body.id, massKg: body.massKg, radiusM: body.radiusM, surfacePassport: body.surfacePassport }, resolution, seedNamespace, startRow, chunkRows: 16 });
  });
}
async function makeDetailedSurfaceTexture(body: OrbitalBody, size: number, signal?: AbortSignal, onProgress?: (progress: SurfaceGenerationProgress) => void, yieldDelayMs = 0, checkpoint?:RasterizedSurfaceCheckpoint|null, onPause?:(checkpoint:RasterizedSurfaceCheckpoint)=>Promise<void>, seedNamespace=body.id, sliceBudgetMs=8): Promise<DetailedSurfaceTextures> {
  const family = classifySurface(body);
  const seed = hashString(seedNamespace);
  // Respect the conservative WebGPU 2D texture limit used by the renderer.
  // Clamp here as a second line of defence even if a caller requests more.
  const workingSize = Math.min(size, 8192);
  const normalizedBodyId = body.id.toLowerCase();
  const workingCanvas = document.createElement("canvas");
  workingCanvas.width = workingSize;
  workingCanvas.height = Math.max(2, Math.floor(workingSize / 2));
  const context = workingCanvas.getContext("2d", { willReadFrequently: true });
  if (!context) {
    workingCanvas.width = 0;
    workingCanvas.height = 0;
    throw new Error("Canvas 2D context is unavailable for detailed surface generation.");
  }
  const width = workingCanvas.width, height = workingCanvas.height;
  const heightCanvas = document.createElement("canvas");
  heightCanvas.width = width;
  heightCanvas.height = height;
  const heightContext = heightCanvas.getContext("2d");
  if (!heightContext) {
    workingCanvas.width = 0;
    workingCanvas.height = 0;
    heightCanvas.width = 0;
    heightCanvas.height = 0;
    throw new Error("Canvas 2D context is unavailable for terrain height generation.");
  }

  // Reuse two scanline buffers instead of allocating thousands of short-lived
  // ImageData objects or two full-resolution buffers (~256 MiB combined).
  const colorRow = context.createImageData(width, 1);
  const heightRow = heightContext.createImageData(width, 1);
  // Longitude is constant down each equirectangular column; reuse its trigonometry for every row.
  const longitudeCos = new Float64Array(width);
  const longitudeSin = new Float64Array(width);
  const longitudeValues = new Float64Array(width);
  for (let x = 0; x < width; x++) {
    const longitude = equirectangularLongitudeAt(x, width);
    longitudeValues[x] = Math.atan2(Math.sin(longitude), Math.cos(longitude));
    longitudeCos[x] = Math.cos(longitude);
    longitudeSin[x] = Math.sin(longitude);
  }
  const saveCheckpoint=async(completedRows:number):Promise<void>=>{
    if(!onPause||completedRows<=0||completedRows>=height)return;
    const [colorBlob,heightBlob]=await Promise.all([
      new Promise<Blob>((resolve,reject)=>workingCanvas.toBlob(blob=>blob?resolve(blob):reject(new Error("Could not encode color raster checkpoint.")),"image/png")),
      new Promise<Blob>((resolve,reject)=>heightCanvas.toBlob(blob=>blob?resolve(blob):reject(new Error("Could not encode height raster checkpoint.")),"image/png"))
    ]);
    await onPause({resolution:workingSize,completedRows,totalRows:height,colorPng:new Uint8Array(await colorBlob.arrayBuffer()),heightPng:new Uint8Array(await heightBlob.arrayBuffer())});
  };
  let startRow=0;
  if(checkpoint&&checkpoint.resolution===workingSize&&checkpoint.totalRows===height&&checkpoint.completedRows>0&&checkpoint.completedRows<height){
    const [colorBitmap,heightBitmap]=await Promise.all([
      createImageBitmap(new Blob([checkpoint.colorPng.slice().buffer as ArrayBuffer],{type:"image/png"})),
      createImageBitmap(new Blob([checkpoint.heightPng.slice().buffer as ArrayBuffer],{type:"image/png"}))
    ]);
    try{context.drawImage(colorBitmap,0,0);heightContext.drawImage(heightBitmap,0,0);startRow=checkpoint.completedRows;}
    finally{colorBitmap.close();heightBitmap.close();}
  }
  let colorTexture: THREE.CanvasTexture | null = null;
  let heightTexture: THREE.CanvasTexture | null = null;
  try {
  const rasterStartedAt = performance.now();
  const rasterStartRow = startRow;
  let workerCompleted = false;
  if (typeof Worker !== "undefined" && typeof OffscreenCanvas !== "undefined") {
    try {
      startRow = await rasterizeSurfaceRowsInWorker(body, workingSize, seedNamespace, startRow, context, heightContext, width, height, signal, onProgress, saveCheckpoint, !!onPause);
      workerCompleted = true;
      console.info("[Astral] Surface raster worker completed: " + normalizedBodyId + " · " + startRow + "/" + height + " rows.");
    } catch (error) {
      if (signal?.aborted || (error instanceof DOMException && error.name === "AbortError")) throw error;
      if (error instanceof SurfaceRasterWorkerError) startRow = error.completedRows;
      console.warn("[Astral] Surface raster worker unavailable for " + normalizedBodyId + "; continuing on the main thread from row " + startRow + ".", error);
    }
  }
  let sliceStartedAt = performance.now();
  if (!workerCompleted) for (let y = startRow; y < height; y++) {
    if (signal?.aborted) { await saveCheckpoint(y); throw new DOMException("Surface generation paused.", "AbortError"); }
    const latitude = equirectangularLatitudeAt(y, height);
    const cosLat = Math.cos(latitude), sinLat = Math.sin(latitude);
    const sampleLatitude = Math.asin(THREE.MathUtils.clamp(sinLat, -1, 1));
    for (let x = 0; x < width; x++) {
      const longitude = longitudeValues[x];
      const sample = applySurfacePassportColor(sampleSurface(family, normalizedBodyId, cosLat * longitudeCos[x], sinLat, cosLat * longitudeSin[x], seed, workingSize >= 1024, sampleLatitude, longitude, body.surfacePassport), body.surfacePassport);
      const rawAlbedo=compressSurfaceAlbedo(sample.color);
      const albedo=workingSize>=1024?applyAtmosphericAlbedo(rawAlbedo,normalizedBodyId):rawAlbedo;
      const index = x * 4;
      colorRow.data[index] = Math.round(albedo[0] * 255);
      colorRow.data[index + 1] = Math.round(albedo[1] * 255);
      colorRow.data[index + 2] = Math.round(albedo[2] * 255);
      colorRow.data[index + 3] = 255;
      const h = Math.round(THREE.MathUtils.clamp(sample.height, 0, 1) * 255);
      heightRow.data[index] = h;
      heightRow.data[index + 1] = h;
      heightRow.data[index + 2] = h;
      heightRow.data[index + 3] = 255;
    }
    context.putImageData(colorRow, 0, y);
    heightContext.putImageData(heightRow, 0, y);
    if ((y + 1) % 32 === 0 || y + 1 === height) onProgress?.({ phase: "rasterize", completed: y + 1, total: height });
    // Persist a resumable checkpoint during long pre-game generation runs. The
    // final completed atlas is stored separately as four PNG tiles.
    if (onPause && (y + 1) % 512 === 0) await saveCheckpoint(y + 1);
    // Yield after a small CPU time slice. This avoids 4K timer wakeups when
    // several rows fit comfortably into one frame budget on faster machines.
    if (y + 1 < height && performance.now() - sliceStartedAt >= sliceBudgetMs) {
      await new Promise<void>(resolve => setTimeout(resolve, yieldDelayMs));
      if (signal?.aborted) { await saveCheckpoint(y+1); throw new DOMException("Surface generation paused.", "AbortError"); }
      sliceStartedAt = performance.now();
    }
  }

  const rasterDurationMs = performance.now() - rasterStartedAt;
  const rasterMegapixels = (width * (height - rasterStartRow)) / 1_000_000;
  console.info("[Astral] Surface raster compute: " + normalizedBodyId + " · " + workingSize + "px · " + rasterMegapixels.toFixed(2) + " MP · " + (rasterDurationMs / 1000).toFixed(2) + " s · " + (rasterMegapixels / Math.max(0.001, rasterDurationMs / 1000)).toFixed(2) + " MP/s.");
  let colorCanvas = workingCanvas;
  if (workingSize !== width) {
    colorCanvas = document.createElement("canvas");
    colorCanvas.width = workingSize;
    colorCanvas.height = Math.max(2, Math.floor(workingSize / 2));
    const colorContext = colorCanvas.getContext("2d");
    if (!colorContext) throw new Error("Canvas 2D context is unavailable for 16K texture assembly.");
    colorContext.imageSmoothingEnabled = true;
    colorContext.imageSmoothingQuality = "high";
    colorContext.drawImage(workingCanvas, 0, 0, colorCanvas.width, colorCanvas.height);
  }
  colorTexture = makeCanvasTexture(colorCanvas, true);
  heightTexture = makeCanvasTexture(heightCanvas, false);
  return { color: colorTexture, height: heightTexture };
  } catch (error) {
    colorTexture?.dispose();
    heightTexture?.dispose();
    // On cancellation or any generation failure, release both 8K backing stores
    // immediately rather than waiting for browser garbage collection.
    workingCanvas.width = 0;
    workingCanvas.height = 0;
    heightCanvas.width = 0;
    heightCanvas.height = 0;
    throw error;
  }
}

/**
 * Procedural rasterization stage. The returned PNG tiles can be persisted and
 * encoded later without keeping the two full-size source canvases alive.
 */
export async function rasterizeKtx2PlanetSurface(
  body: OrbitalBody,
  resolution = 8192,
  signal?: AbortSignal,
  onProgress?: (progress: SurfaceGenerationProgress) => void,
  yieldDelayMs = 0,
  checkpoint?:RasterizedSurfaceCheckpoint|null,
  onPause?:(checkpoint:RasterizedSurfaceCheckpoint)=>Promise<void>,
  seedNamespace=body.id,
  sliceBudgetMs=8
): Promise<RasterizedSurfacePngTile[]> {
  const safeResolution = Math.min(resolution, 8192);
  if (signal?.aborted) throw new DOMException("Surface generation aborted.", "AbortError");
  const detailed = await makeDetailedSurfaceTexture(body, safeResolution, signal, onProgress, yieldDelayMs, checkpoint, onPause, seedNamespace, sliceBudgetMs);
  const colorCanvas = detailed.color.image as HTMLCanvasElement;
  const heightCanvas = detailed.height.image as HTMLCanvasElement;
  try {
    return await rasterizeSurfacePngTiles(colorCanvas, heightCanvas, {
      signal,
      onProgress: (completed, total) => onProgress?.({ phase: "package", completed, total })
    });
  } finally {
    detailed.color.dispose();
    detailed.height.dispose();
    colorCanvas.width = 0;
    colorCanvas.height = 0;
    heightCanvas.width = 0;
    heightCanvas.height = 0;
  }
}

/** Basis encoding stage. This function never reruns procedural surface sampling. */
export async function encodeRasterizedKtx2Surface(
  rasterized: readonly RasterizedSurfacePngTile[],
  signal?: AbortSignal,
  onProgress?: (progress: SurfaceGenerationProgress) => void
): Promise<Ktx2SurfaceTileData[]> {
  const encoded = await encodeRasterizedSurfacePngTiles(rasterized, {
    signal,
    onProgress: (completed, total) => onProgress?.({ phase: "encode", completed: completed * 2, total: total * 2 }),
    onEncodeStage: stage => onProgress?.({
      phase: "encode", completed: stage.completed ?? (stage.tile - 1) * 2,
      total: stage.totalOperations ?? stage.totalTiles * 2, stage: stage.kind,
      state: stage.state, durationMs: stage.durationMs, tile: stage.tile, tilesTotal: stage.totalTiles
    })
  });
  return encoded;
}

/** Compatibility wrapper for callers that still need rasterization and encoding together. */
export async function generateKtx2PlanetSurface(
  body: OrbitalBody,
  resolution = 8192,
  signal?: AbortSignal,
  onProgress?: (progress: SurfaceGenerationProgress) => void
): Promise<Ktx2SurfaceTileData[]> {
  const rasterized = await rasterizeKtx2PlanetSurface(body, resolution, signal, onProgress);
  return encodeRasterizedKtx2Surface(rasterized, signal, onProgress);
}

/**
 * Replaces the quick 256px albedo with a streamed high-resolution texture after the scene is interactive.
 * The same seeded macro terrain is retained, with additional deterministic micro-detail
 * enabled above the 256px fallback so high-resolution upgrades add real surface detail.
 */
export async function upgradePlanetTexture(mesh: THREE.Mesh, body: OrbitalBody, resolution = 2048, signal?: AbortSignal): Promise<boolean> {
  const material = mesh.material;
  if (!(material instanceof THREE.MeshStandardMaterial) && !(material instanceof THREE.MeshBasicMaterial)) return false;
  const safeResolution = Math.min(resolution, 8192);
  if (mesh.userData.surfaceTextureResolution >= safeResolution) return false;
  const detailed = await makeDetailedSurfaceTexture(body, safeResolution, signal);
  const previousMap = material.map;
  const previousBump = material instanceof THREE.MeshStandardMaterial ? material.bumpMap : null;
  // Keep the original low-resolution map as an always-resident fallback.
  mesh.userData.baseSurfaceMap ??= previousMap;
  mesh.userData.baseSurfaceBumpMap ??= previousBump;
  mesh.userData.highSurfaceColorMap = detailed.color;
  mesh.userData.highSurfaceHeightMap = detailed.height;
  material.map = detailed.color;
  if (material instanceof THREE.MeshStandardMaterial) {
    material.emissiveMap = null;
    material.bumpMap = detailed.height;
    material.bumpScale = surfaceBumpScale(body);
  }
  material.needsUpdate = true;
  mesh.userData.surfaceTextureResolution = safeResolution;
  return true;
}

/** Restores a previously compressed high-resolution surface without regenerating it. */
export async function restorePlanetTexture(
  mesh: THREE.Mesh,
  body: OrbitalBody,
  cache: CompressedSurfaceCache,
  resolution: number,
  signal?: AbortSignal
): Promise<boolean> {
  const material = mesh.material;
  if (!(material instanceof THREE.MeshStandardMaterial) && !(material instanceof THREE.MeshBasicMaterial)) return false;
  if (signal?.aborted) throw new DOMException("Surface restore aborted.", "AbortError");
  const cached = await cache.restore(body.id, signal);
  if (signal?.aborted) {
    cached?.color.dispose();
    cached?.height.dispose();
    cache.releaseGpu(body.id);
    throw new DOMException("Surface restore aborted.", "AbortError");
  }
  if (!cached) return false;
  mesh.userData.baseSurfaceMap ??= material.map;
  if (material instanceof THREE.MeshStandardMaterial) {
    mesh.userData.baseSurfaceBumpMap ??= material.bumpMap;
  }
  mesh.userData.highSurfaceColorMap = cached.color;
  mesh.userData.highSurfaceHeightMap = cached.height;
  material.map = cached.color;
  if (material instanceof THREE.MeshStandardMaterial) {
    material.emissiveMap = null;
    material.bumpMap = cached.height;
    material.bumpScale = surfaceBumpScale(body);
  }
  material.needsUpdate = true;
  mesh.userData.surfaceTextureResolution = resolution;
  return true;
}

/** Returns a body to its quick fallback map and releases its GPU-side high-resolution maps. */
export function downgradePlanetTexture(mesh: THREE.Mesh, bodyId: string, cache: CompressedSurfaceCache): boolean {
  if (Array.isArray(mesh.material)) {
    if (!restoreKtx2SurfaceBase(mesh, true)) return false;
    cache.releaseGpu(bodyId);
    return true;
  }
  const material = mesh.material;
  if (!(material instanceof THREE.MeshStandardMaterial) && !(material instanceof THREE.MeshBasicMaterial)) return false;
  const baseMap = mesh.userData.baseSurfaceMap as THREE.Texture | undefined;
  const highColor = mesh.userData.highSurfaceColorMap as THREE.Texture | undefined;
  const highHeight = mesh.userData.highSurfaceHeightMap as THREE.Texture | undefined;
  if (!baseMap || !highColor) return false;
  material.map = baseMap;
  if (material instanceof THREE.MeshStandardMaterial) {
    material.emissiveMap = null;
    material.bumpMap = (mesh.userData.baseSurfaceBumpMap as THREE.Texture | null | undefined) ?? null;
  }
  material.needsUpdate = true;
  highColor.dispose();
  if (highHeight && highHeight !== highColor) highHeight.dispose();
  cache.releaseGpu(bodyId);
  delete mesh.userData.highSurfaceColorMap;
  delete mesh.userData.highSurfaceHeightMap;
  mesh.userData.surfaceTextureResolution = 256;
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
  const geometry = new THREE.SphereGeometry(1, gas ? 96 : largeBody ? 192 : 64, gas ? 64 : largeBody ? 128 : 48);
  if (!gas) {
    const position = geometry.getAttribute("position") as THREE.BufferAttribute;
    const direction = new THREE.Vector3();
    for (let i = 0; i < position.count; i++) {
      direction.fromBufferAttribute(position, i).normalize();
      const relief = surfaceHeight(direction, family, seed, body.id);
      position.setXYZ(i, direction.x * (1 + relief), direction.y * (1 + relief), direction.z * (1 + relief));
    }
    position.needsUpdate = true;
    geometry.computeVertexNormals();
  }
  const texture = makeSurfaceTexture(family, body.id, seed, size, body.surfacePassport);
  const material = new THREE.MeshStandardMaterial({
    map: texture,
    // Keep albedo slightly restrained; surface color must not self-illuminate.
    color: new THREE.Color(0xffffff),
    roughness: gas ? 0.94 : family === "icy" ? 0.78 : 0.9,
    metalness: 0,
  });
  const mesh = new THREE.Mesh(geometry, material);
  mesh.userData.surfaceTextureResolution = size;
  mesh.scale.setScalar(radius);
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  // Atmosphere is attached only after the maximum-resolution surface is GPU-resident.
  const atmosphere = null;
  return { mesh, atmosphere, family, renderDomain: "surface-to-atmosphere-top" };
}
