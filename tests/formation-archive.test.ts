import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";
import { finalizePlanetarySystem, PSFE_DEFAULT_ENDPOINT_AGE_SECONDS } from "../src/formation/system-finalization";
import {
  createFormationArchive,
  exportFormationArchive,
  serializeFormationArchive
} from "../src/formation/formation-archive";

function system() {
  const stellarMassKg = 1.98847e30;
  const dynamics = resolveGravitationalEncounters(stellarMassKg, [{
    id: "terra", massKg: 5.9722e24, semiMajorAxisM: ASTRONOMICAL_UNIT,
    eccentricity: 0.0167, inclinationRad: 0.01, meanAnomalyRad: 0.4,
    physicalRadiusM: 6.371e6
  }], 1e6, { maximumTimeStepSeconds: 1e5 });
  return finalizePlanetarySystem({
    id: "archive-system",
    endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
    stellar: {
      id: "star", name: "G-type star", massKg: stellarMassKg,
      radiusM: 6.957e8, luminosityW: 3.828e26,
      ageSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      evolutionState: "main-sequence"
    },
    dynamics
  });
}

describe("PSFE stage 9C formation archive", () => {
  it("stores the seed, model version, complete stage snapshots and endpoint", () => {
    const snapshot = system();
    const archive = createFormationArchive({
      seed: "psfe-seed-0001",
      modelVersion: "0.1.0",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      finalizedSystem: snapshot,
      stageSnapshots: {
        stage1Disk: { id: "disk", radialGrid: [1, 2, 3] },
        stage6Encounters: { events: snapshot.encounterEvents },
        stage8Satellites: { ids: ["moon-a", "moon-b"] }
      }
    });
    const restored = JSON.parse(exportFormationArchive(archive));
    expect(restored.seed).toBe("psfe-seed-0001");
    expect(restored.modelVersion).toBe("0.1.0");
    expect(restored.stageSnapshots.stage8Satellites.ids).toEqual(["moon-a", "moon-b"]);
    expect(restored.finalizedSystem.id).toBe("archive-system");
    expect(archive.serializedByteLength).toBeGreaterThan(0);
  });

  it("produces stable canonical JSON and checksum for identical inputs", () => {
    const input = {
      seed: "repeatable-seed",
      modelVersion: "0.1.0",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      finalizedSystem: system(),
      stageSnapshots: { z: { value: 2 }, a: { value: 1 } }
    };
    const first = createFormationArchive(input);
    const second = createFormationArchive(input);
    expect(first.checksumFnv1a32).toBe(second.checksumFnv1a32);
    expect(exportFormationArchive(first)).toBe(exportFormationArchive(second));
  });

  it("canonicalizes object keys independent of insertion order", () => {
    expect(serializeFormationArchive({ b: 2, a: 1 }))
      .toBe(serializeFormationArchive({ a: 1, b: 2 }));
  });

  it("rejects invalid seeds, endpoint mismatch, non-finite and cyclic history", () => {
    const finalizedSystem = system();
    const base = {
      seed: "valid",
      modelVersion: "0.1.0",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      finalizedSystem
    };
    expect(() => createFormationArchive({
      ...base, seed: "", stageSnapshots: { disk: {} }
    })).toThrow(RangeError);
    expect(() => createFormationArchive({
      ...base, endpointAgeSeconds: 1, stageSnapshots: { disk: {} }
    })).toThrow(RangeError);
    expect(() => serializeFormationArchive({ invalid: Number.NaN })).toThrow(RangeError);
    const circular: Record<string, unknown> = {};
    circular.self = circular;
    expect(() => serializeFormationArchive(circular)).toThrow(RangeError);
  });
});
