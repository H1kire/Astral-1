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

self.onmessage = async (event: MessageEvent<EncodeRequest>) => {
  const { id, colorPng, heightPng } = event.data;
  try {
    // Basis Universal runs away from the render thread so large tiles cannot freeze the scene.
    const color = await encodeToKTX2(new Uint8Array(colorPng), {
      isUASTC: false,
      qualityLevel: 128,
      isKTX2File: true,
      generateMipmap: true
    });
    const heightMap = await encodeToKTX2(new Uint8Array(heightPng), {
      isUASTC: true,
      isKTX2File: true,
      generateMipmap: true,
      isNormalMap: false
    });
    const response: EncodeSuccess = {
      id,
      color: color.buffer.slice(color.byteOffset, color.byteOffset + color.byteLength),
      heightMap: heightMap.buffer.slice(heightMap.byteOffset, heightMap.byteOffset + heightMap.byteLength)
    };
    self.postMessage(response, [response.color, response.heightMap]);
  } catch (error) {
    const response: EncodeFailure = {
      id,
      error: error instanceof Error ? error.message : String(error)
    };
    self.postMessage(response);
  }
};
