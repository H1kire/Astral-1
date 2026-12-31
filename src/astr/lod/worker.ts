import initAstrCore, { generate_lod_tile } from "../wasm/pkg/astr_core.js";

interface TileRequest {
  id: number;
  face: number;
  level: number;
  tileX: number;
  tileY: number;
  tilesPerFace: number;
  seed: number;
  family: number;
}

interface TileBuffers {
  positions: Float32Array;
  normals: Float32Array;
  uvs: Float32Array;
  indices: Uint32Array;
}

let initialized: Promise<unknown> | null = null;
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<TileRequest>) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
};

scope.onmessage = (event) => {
  const request = event.data;
  void (async () => {
    initialized ??= initAstrCore();
    await initialized;
    const buffers = generate_lod_tile(
      request.face,
      request.level,
      request.tileX,
      request.tileY,
      request.tilesPerFace,
      request.seed,
      request.family
    ) as TileBuffers;
    scope.postMessage({ id: request.id, buffers }, [
      buffers.positions.buffer as ArrayBuffer,
      buffers.normals.buffer as ArrayBuffer,
      buffers.uvs.buffer as ArrayBuffer,
      buffers.indices.buffer as ArrayBuffer
    ]);
  })().catch((error: unknown) => {
    scope.postMessage({ id: request.id, error: error instanceof Error ? error.message : String(error) });
  });
};
