import { describe, expect, it } from "vitest";
import { surfaceReliefForTests } from "./index";

describe("body-specific procedural surface relief", () => {
  it("is deterministic for a body, direction and seed", () => {
    const sample = [0.31, 0.72, -0.61] as const;
    expect(surfaceReliefForTests("miranda", sample, 1234)).toBe(surfaceReliefForTests("miranda", sample, 1234));
  });

  it("produces distinct relief signatures for geologically different moons", () => {
    const sample = [0.31, 0.72, -0.61] as const;
    const oldCratered = surfaceReliefForTests("callisto", sample, 1234);
    const tectonic = surfaceReliefForTests("miranda", sample, 1234);
    const volatile = surfaceReliefForTests("enceladus", sample, 1234);
    expect(new Set([oldCratered, tectonic, volatile]).size).toBeGreaterThan(1);
  });

  it("keeps relief bounded and finite across representative body classes", () => {
    const bodies = ["mercury", "earth", "mars", "moon", "phobos", "europa", "titan", "miranda"];
    for (const id of bodies) {
      const relief = surfaceReliefForTests(id, [0.2, -0.7, 0.68], 99);
      expect(Number.isFinite(relief)).toBe(true);
      expect(Math.abs(relief)).toBeLessThan(0.02);
    }
  });
});
