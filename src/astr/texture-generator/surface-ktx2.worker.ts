import { encodeToKTX2 } from "ktx2-encoder";

interface EncodeRequest {
  id: number;
  colorPng: ArrayBuffer;
  heightPng: ArrayBuffer;
}

interface EncodeSuccess {
  id: number;
  color: ArrayBuffer;
  heightMap: ArrayBuffer;
}

interface EncodeFailure {
  id: number;
  error: string;
}

interface EncoderWorkerScope {
  onmessage: ((event: MessageEvent<EncodeRequest>) => void) | null;
  postMessage(message: EncodeSuccess | EncodeFailure, transfer?: Transferable[]): void;
}

// The project TypeScript config includes DOM types rather than the separate WebWorker lib.
const workerScope = globalThis as unknown as EncoderWorkerScope;

workerScope.onmessage = async (event: MessageEvent<EncodeRequest>) => {
  const { id, colorPng, heightPng } = event.data;
  try {
    // Basis Universal runs away from the render thread so large tiles cannot freeze the scene.
    const color = await encodeToKTX2(new Uint8Array(colorPng), {
      isUASTC: false,
      qualityLevel: 128,
      isKTX2File: true,
      generateMipmap: true,
      isYFlip: true,
      isPerceptual: false,
      isSetKTX2SRGBTransferFunc: false
    });
    const heightMap = await encodeToKTX2(new Uint8Array(heightPng), {
      isUASTC: true,
      isKTX2File: true,
      generateMipmap: true,
      isYFlip: true,
      isPerceptual: false,
      isSetKTX2SRGBTransferFunc: false,
      isNormalMap: false
    });
    const response: EncodeSuccess = {
      id,
      color: color.buffer.slice(color.byteOffset, color.byteOffset + color.byteLength) as ArrayBuffer,
      heightMap: heightMap.buffer.slice(heightMap.byteOffset, heightMap.byteOffset + heightMap.byteLength) as ArrayBuffer
    };
    workerScope.postMessage(response, [response.color, response.heightMap]);
  } catch (error) {
    const response: EncodeFailure = {
      id,
      error: error instanceof Error ? error.message : String(error)
    };
    workerScope.postMessage(response);
  }
};
