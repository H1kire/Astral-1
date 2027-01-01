export interface AstralGameState {
  version: 1;
  systemId: string;
  savedAt: number;
  simulatedSeconds: number;
  timeScale: number;
  nBody: {
    ids: string[];
    masses: number[];
    positions: [number, number, number][];
    velocities: [number, number, number][];
  };
  camera: {
    yaw: number;
    pitch: number;
    distance: number;
    target: [number, number, number];
    focusId: string | null;
  };
  orbitsVisible: boolean;
  labelsVisible: boolean;
}

const DATABASE_NAME = "astral-local-game-state";
const DATABASE_VERSION = 1;
const STORE_NAME = "systems";

function openDatabase(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  return new Promise(resolve => {
    const request = indexedDB.open(DATABASE_NAME, DATABASE_VERSION);
    request.onupgradeneeded = () => {
      const database = request.result;
      if (!database.objectStoreNames.contains(STORE_NAME)) {
        database.createObjectStore(STORE_NAME, { keyPath: "systemId" });
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => resolve(null);
    request.onblocked = () => resolve(null);
  });
}

export function validateAstralGameState(value: unknown, systemId: string): value is AstralGameState {
  if (!value || typeof value !== "object") return false;
  const state = value as Partial<AstralGameState>;
  const camera = state.camera;
  return state.version === 1 &&
    state.systemId === systemId &&
    Number.isFinite(state.simulatedSeconds) &&
    Number.isFinite(state.timeScale) && state.timeScale! >= 0 &&
    !!state.nBody && Array.isArray(state.nBody.ids) && state.nBody.ids.length > 0 &&
    Array.isArray(state.nBody.masses) && state.nBody.masses.length === state.nBody.ids.length &&
    Array.isArray(state.nBody.positions) && state.nBody.positions.length === state.nBody.ids.length &&
    Array.isArray(state.nBody.velocities) && state.nBody.velocities.length === state.nBody.ids.length &&
    state.nBody.ids.every(id => typeof id === "string") &&
    state.nBody.masses.every(mass => Number.isFinite(mass) && mass > 0) &&
    state.nBody.positions.every(vector => Array.isArray(vector) && vector.length === 3 && vector.every(Number.isFinite)) &&
    state.nBody.velocities.every(vector => Array.isArray(vector) && vector.length === 3 && vector.every(Number.isFinite)) &&
    !!camera &&
    Number.isFinite(camera.yaw) &&
    Number.isFinite(camera.pitch) && camera.pitch! >= -Math.PI / 2 && camera.pitch! <= Math.PI / 2 &&
    Number.isFinite(camera.distance) && camera.distance! > 0 &&
    Array.isArray(camera.target) && camera.target.length === 3 && camera.target.every(Number.isFinite) &&
    (camera.focusId === null || typeof camera.focusId === "string") &&
    typeof state.orbitsVisible === "boolean" &&
    typeof state.labelsVisible === "boolean";
}

export async function loadAstralGameState(systemId: string): Promise<AstralGameState | null> {
  const database = await openDatabase();
  if (!database) return null;
  try {
    const value = await new Promise<unknown>((resolve, reject) => {
      const request = database.transaction(STORE_NAME, "readonly").objectStore(STORE_NAME).get(systemId);
      request.onsuccess = () => resolve(request.result ?? null);
      request.onerror = () => reject(request.error ?? new Error("Could not read local game state."));
    });
    return validateAstralGameState(value, systemId) ? value : null;
  } catch {
    return null;
  } finally {
    database.close();
  }
}

export async function saveAstralGameState(state: AstralGameState): Promise<boolean> {
  if (!validateAstralGameState(state, state.systemId)) return false;
  const database = await openDatabase();
  if (!database) return false;
  try {
    return await new Promise(resolve => {
      const transaction = database.transaction(STORE_NAME, "readwrite");
      transaction.objectStore(STORE_NAME).put({ ...state, savedAt: Date.now() });
      transaction.oncomplete = () => resolve(true);
      transaction.onerror = () => resolve(false);
      transaction.onabort = () => resolve(false);
    });
  } catch {
    return false;
  } finally {
    database.close();
  }
}
