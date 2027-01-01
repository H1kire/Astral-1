import { encodeToKTX2 } from "ktx2-encoder";

type EncodeKind = "color" | "height";
interface EncodeRequest { id: number; kind: EncodeKind; png: ArrayBuffer; }
interface EncodeProgress { id: number; kind: EncodeKind; state: "started" | "completed"; durationMs?: number; data?: ArrayBuffer; }
interface EncodeFailure { id: number; kind: EncodeKind; error: string; }
interface EncoderWorkerScope {
  onmessage: ((event: MessageEvent<EncodeRequest>) => void) | null;
  postMessage(message: EncodeProgress | EncodeFailure, transfer?: Transferable[]): void;
}
const workerScope = globalThis as unknown as EncoderWorkerScope;

workerScope.onmessage = async (event: MessageEvent<EncodeRequest>) => {
  const { id, kind, png } = event.data;
  const startedAt = performance.now();
  workerScope.postMessage({ id, kind, state: "started" });
  try {
    const encoded = await encodeToKTX2(new Uint8Array(png), kind === "color" ? {
      // ETC1S is appropriate for albedo. A slightly lighter search keeps
      // large 4K tiles responsive without materially changing the palette.
      isUASTC: false,
      qualityLevel: 112,
      compressionLevel: 1,
      isKTX2File: true,
      generateMipmap: true,
      isYFlip: true,
      isPerceptual: false,
      isSetKTX2SRGBTransferFunc: false
    } : {
      // Height is a data map, so retain UASTC's stable 4×4 representation.
      // Quality 0 is Basis' fastest UASTC preset; skipping optional Zstd
      // supercompression avoids a second expensive CPU pass over every mip.
      // The KTX2 payload remains universally transcodable by Three.js.
      isUASTC: true,
      uastcLDRQualityLevel: 0,
      needSupercompression: false,
      isKTX2File: true,
      generateMipmap: true,
      isYFlip: true,
      isPerceptual: false,
      isSetKTX2SRGBTransferFunc: false,
      isNormalMap: false
    });
    const data = encoded.buffer.slice(encoded.byteOffset, encoded.byteOffset + encoded.byteLength) as ArrayBuffer;
    workerScope.postMessage({ id, kind, state: "completed", durationMs: performance.now() - startedAt, data }, [data]);
  } catch (error) {
    workerScope.postMessage({ id, kind, error: error instanceof Error ? error.message : String(error) });
  }
};
