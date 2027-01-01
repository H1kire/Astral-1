import { sampleSurface, classifySurface, applySurfacePassportColor } from "./index";
import type { SurfacePassport } from "../../physics";
import { applyAtmosphericAlbedo } from "../scene/planetary-atmosphere";
import { equirectangularLatitudeAt, equirectangularLongitudeAt } from "./surface-raster-coordinates";

type RasterRequest = { type: "generate"; id: number; body: { id: string; massKg: number; radiusM: number; surfacePassport?: SurfacePassport | null }; resolution: number; seedNamespace: string; startRow: number; chunkRows: number };
type RasterAck = { type: "ack"; id: number };
type RasterMessage = RasterRequest | RasterAck;
type RasterWorkerScope = { onmessage: ((event: MessageEvent<RasterMessage>) => void) | null; postMessage(message: unknown, transfer?: Transferable[]): void };
const scope = globalThis as unknown as RasterWorkerScope;
let waitingForAck: (() => void) | null = null;

function hashString(value: string): number {
  let hash = 2166136261;
  for (let i = 0; i < value.length; i++) { hash ^= value.charCodeAt(i); hash = Math.imul(hash, 16777619); }
  return hash >>> 0;
}
function clamp01(value: number): number { return Math.max(0, Math.min(1, value)); }

async function generate(request: RasterRequest): Promise<void> {
  const { id, body, resolution, seedNamespace, startRow, chunkRows } = request;
  const width = resolution;
  const height = Math.max(2, Math.floor(resolution / 2));
  const normalizedBodyId = body.id.toLowerCase();
  const family = classifySurface(body);
  const seed = hashString(seedNamespace);
  const longitudeCos = new Float64Array(width);
  const longitudeSin = new Float64Array(width);
  const longitudeValues = new Float64Array(width);
  for (let x = 0; x < width; x++) {
    const longitude = equirectangularLongitudeAt(x, width);
    longitudeCos[x] = Math.cos(longitude);
    longitudeSin[x] = Math.sin(longitude);
    longitudeValues[x] = Math.atan2(Math.sin(longitude), Math.cos(longitude));
  }
  for (let row = startRow; row < height; row += chunkRows) {
    const rows = Math.min(chunkRows, height - row);
    const color = new Uint8ClampedArray(width * rows * 4);
    const heightMap = new Uint8ClampedArray(width * rows * 4);
    for (let localY = 0; localY < rows; localY++) {
      const y = row + localY;
      const latitude = equirectangularLatitudeAt(y, height);
      const cosLat = Math.cos(latitude);
      const sinLat = Math.sin(latitude);
      const sampleLatitude = latitude;
      for (let x = 0; x < width; x++) {
        const sample = applySurfacePassportColor(sampleSurface(family, normalizedBodyId, cosLat * longitudeCos[x], sinLat, cosLat * longitudeSin[x], seed, resolution >= 1024, sampleLatitude, longitudeValues[x], body.surfacePassport), body.surfacePassport);
        const clamped: [number, number, number] = [clamp01(sample.color[0]), clamp01(sample.color[1]), clamp01(sample.color[2])];
        const raw = applyAtmosphericAlbedo(clamped, normalizedBodyId);
        const index = (localY * width + x) * 4;
        color[index] = Math.round(clamp01(raw[0]) * 255);
        color[index + 1] = Math.round(clamp01(raw[1]) * 255);
        color[index + 2] = Math.round(clamp01(raw[2]) * 255);
        color[index + 3] = 255;
        const h = Math.round(clamp01(sample.height) * 255);
        heightMap[index] = h; heightMap[index + 1] = h; heightMap[index + 2] = h; heightMap[index + 3] = 255;
      }
    }
    scope.postMessage({ type: "chunk", id, startRow: row, rows, color: color.buffer, height: heightMap.buffer }, [color.buffer, heightMap.buffer]);
    await new Promise<void>(resolve => { waitingForAck = resolve; });
    waitingForAck = null;
  }
  scope.postMessage({ type: "done", id });
}

scope.onmessage = event => {
  const message = event.data;
  if (message.type === "ack") { if (waitingForAck) waitingForAck(); return; }
  void generate(message).catch(error => scope.postMessage({ type: "error", id: message.id, error: error instanceof Error ? error.message : String(error) }));
};