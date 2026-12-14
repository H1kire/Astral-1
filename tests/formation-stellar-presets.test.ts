import { describe, expect, it } from "vitest";
import {
  createFormationDiskPreset,
  createFormationStarPreset
} from "../src/formation/formation-engine";
import { evolveStarToEndpoint } from "../src/formation/stellar-evolution";

const SOLAR_MASS = 1.98847e30;
const AU = 149_597_870_700;

describe("PSFE stellar population initial-condition factories", () => {
  it("creates consistent stellar properties across low-, solar- and high-mass stars", () => {
    for (const massSolar of [0.08, 0.2, 0.7, 1, 2, 10, 50, 150]) {
      const star = createFormationStarPreset(massSolar, 0.7, `star-${massSolar}`);
      const evolved = evolveStarToEndpoint({
        id: star.id, initialMassKg: star.massKg, initialAgeSeconds: 0,
        endpointAgeSeconds: 1, metallicitySolar: star.metallicitySolar
      });
      expect(star.massKg).toBeCloseTo(massSolar * SOLAR_MASS, 8);
      expect(star.radiusM).toBeCloseTo(evolved.initialRadiusM, 8);
      expect(star.luminosityW).toBeCloseTo(evolved.initialLuminosityW, 8);
      expect(star.name).toMatch(/^[OBAFGKM]-type main-sequence star$/);
    }
  });

  it("scales disk mass with stellar mass and converts stellar metallicity to disk dex", () => {
    const star = createFormationStarPreset(0.7, 0.5, "metal-poor-k-star");
    const disk = createFormationDiskPreset(star, {
      diskMassFraction: 0.04,
      innerRadiusAu: 0.08,
      outerRadiusAu: 80,
      characteristicRadiusAu: 25
    });
    expect(disk.diskMassKg / star.massKg).toBeCloseTo(0.04, 12);
    expect(disk.metallicityDex).toBeCloseTo(Math.log10(0.5), 12);
    expect(disk.innerRadiusM).toBeCloseTo(0.08 * AU, 8);
    expect(disk.outerRadiusM).toBeCloseTo(80 * AU, 8);
    expect(disk.pressureBumps).toEqual([]);
  });

  it("keeps disk mass fraction explicit and rejects physically inconsistent presets", () => {
    const star = createFormationStarPreset(1);
    expect(() => createFormationDiskPreset(star, {
      diskMassFraction: 0.5,
      innerRadiusAu: 0.1,
      outerRadiusAu: 100,
      characteristicRadiusAu: 30
    })).toThrow(RangeError);
    expect(() => createFormationDiskPreset(star, {
      diskMassFraction: 0.03,
      innerRadiusAu: 10,
      outerRadiusAu: 5,
      characteristicRadiusAu: 7
    })).toThrow(RangeError);
    expect(() => createFormationStarPreset(0.01)).toThrow(RangeError);
  });

  it("does not silently inject Solar System-specific pressure traps", () => {
    const star = createFormationStarPreset(1.3, 1.2);
    const disk = createFormationDiskPreset(star, {
      diskMassFraction: 0.025,
      innerRadiusAu: 0.1,
      outerRadiusAu: 150,
      characteristicRadiusAu: 50
    });
    expect(disk.pressureBumps).toHaveLength(0);
    expect(disk.diskMassKg).toBeGreaterThan(0);
  });
});
