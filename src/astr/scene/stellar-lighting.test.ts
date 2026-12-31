import { describe, expect, it } from "vitest";
import {
  STELLAR_AMBIENT_INTENSITY,
  STELLAR_DIRECT_INTENSITY,
  STELLAR_HEMISPHERE_INTENSITY,
} from "./stellar-lighting";

describe("AU-scale stellar lighting", () => {
  it("provides positive finite direct and environment illumination", () => {
    for (const intensity of [
      STELLAR_DIRECT_INTENSITY,
      STELLAR_HEMISPHERE_INTENSITY,
      STELLAR_AMBIENT_INTENSITY,
    ]) {
      expect(Number.isFinite(intensity)).toBe(true);
      expect(intensity).toBeGreaterThan(0);
    }
  });

  it("keeps direct starlight stronger than the environment fill", () => {
    expect(STELLAR_DIRECT_INTENSITY).toBeGreaterThan(STELLAR_HEMISPHERE_INTENSITY);
    expect(STELLAR_DIRECT_INTENSITY).toBeGreaterThan(STELLAR_AMBIENT_INTENSITY);
  });
});
