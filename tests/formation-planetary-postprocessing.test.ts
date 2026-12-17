import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { ProtoplanetaryDiskEvolution } from "../src/formation/disk-evolution";
import { postProcessFormedEmbryos } from "../src/formation/planetary-postprocessing";

const SOLAR_MASS = 1.98847e30;
const SOLAR_LUMINOSITY = 3.828e26;
const EARTH_MASS = 5.9722e24;

describe("PSFE stage 10C — planetary physical post-processing", () => {
  it("uses a finite shared gas reservoir and returns interior, atmosphere and class data", () => {
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: SOLAR_MASS,
      stellarLuminosityW: SOLAR_LUMINOSITY,
      stellarRadiusM: 695_700_000,
      diskMassKg: 0.05 * SOLAR_MASS,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
      outerRadiusM: 100 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 30 * ASTRONOMICAL_UNIT
    });
    const evolution = new ProtoplanetaryDiskEvolution(disk);
    const gasSnapshot = evolution.advance(1e6);
    const embryo = {
      id: "embryo-test",
      massKg: 5 * EARTH_MASS,
      semiMajorAxisM: 2 * ASTRONOMICAL_UNIT,
      eccentricity: 0.01,
      inclinationRad: 0.005,
      physicalRadiusM: 8e6,
      accretedMassKg: 0,
      feedingZoneMassKg: 0,
      isolationMassEstimateKg: 5 * EARTH_MASS,
      feedingZoneDepletionFraction: 0
    };
    const result = postProcessFormedEmbryos({
      disk,
      gasSnapshot,
      embryos: [embryo],
      stellarMassKg: SOLAR_MASS,
      stellarLuminosityW: SOLAR_LUMINOSITY,
      stellarAgeAtStartSeconds: 1e6,
      endpointAgeSeconds: 1e9,
      remainingDiskLifetimeSeconds: 1e7
    });
    expect(result.bodies).toHaveLength(1);
    expect(result.gasAllocation.allocatedGasMassKg).toBeGreaterThan(0);
    expect(result.bodies[0].gasAvailableKg).toBeGreaterThan(0);
    expect(result.bodies[0].finalMassKg).toBeGreaterThan(0);
    expect(result.bodies[0].interior.physicalRadiusM).toBeGreaterThan(0);
    expect(result.bodies[0].structure.totalMassKg).toBe(result.bodies[0].finalMassKg);
    expect(Math.abs(result.bodies[0].structure.massConservationErrorKg) / result.bodies[0].finalMassKg).toBeLessThan(1e-10);
    expect(result.bodies[0].structure.layers.some(layer => layer.id === "iron-core")).toBe(true);
    expect(result.bodies[0].structure.layers.some(layer => layer.id === "silicate-mantle")).toBe(true);
    if (result.bodies[0].atmosphere.atmosphericMassKg > 0) {
      expect(result.bodies[0].structure.geometry).toBe("unresolved");
      expect(result.bodies[0].structure.equivalentRadiusM).toBeNull();
      expect(result.bodies[0].structure.layers.some(layer => layer.id === "atmosphere")).toBe(true);
    } else {
      expect(result.bodies[0].structure.geometry).toBe("spherical");
    }
    expect(result.bodies[0].atmosphere.massConservationErrorKg /
      result.bodies[0].finalMassKg).toBeLessThan(1e-10);
    expect(result.bodies[0].classification.id).toBe("embryo-test");
    expect(result.bodies[0].thermal.integrationStepCount).toBe(256);
    expect(Math.abs(result.massConservationErrorKg) /
      result.totalFinalMassKg).toBeLessThan(1e-10);
  });
});
