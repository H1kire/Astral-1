import { describe, expect, it } from "vitest";
import { validateAstralGameState, type AstralGameState } from "./game-state";

const validState: AstralGameState = {
  version: 1,
  systemId: "sol",
  savedAt: 1,
  simulatedSeconds: 42,
  timeScale: 1,
  nBody: { ids: ["sun"], masses: [1.9e30], positions: [[0, 0, 0]], velocities: [[0, 0, 0]] },
  camera: { yaw: 0.7, pitch: 1.1, distance: 38, target: [0, 0, 0], focusId: "earth" },
  orbitsVisible: true,
  labelsVisible: true
};

describe("browser-local game state", () => {
  it("accepts a complete state for the requested star system", () => {
    expect(validateAstralGameState(validState, "sol")).toBe(true);
  });

  it("rejects state belonging to another star system", () => {
    expect(validateAstralGameState(validState, "alpha-centauri")).toBe(false);
  });

  it("rejects invalid camera and simulation values", () => {
    expect(validateAstralGameState({ ...validState, camera: { ...validState.camera, distance: 0 } }, "sol")).toBe(false);
    expect(validateAstralGameState({ ...validState, simulatedSeconds: Number.NaN }, "sol")).toBe(false);
  });
});
