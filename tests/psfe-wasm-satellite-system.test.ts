import { beforeAll, describe, expect, it } from "vitest";
// @ts-expect-error -- Node built-ins are used only by this Vitest test, not by the browser app.
import { readFileSync } from "node:fs";
import { initSync, run_satellite_system_pipeline_json } from "../src/formation/wasm/pkg/psfe_core.js";
import { formCircumplanetarySatelliteSystems } from "../src/formation/circumplanetary-disk-formation";
import { runRustCircumplanetaryFormation } from "../src/formation/wasm-satellite-system";
import type { DiskEvolutionSnapshot } from "../src/formation/disk-evolution";

describe("PSFE Rust satellite-system lifecycle WASM", () => {
  beforeAll(() => {
    const wasmBytes = readFileSync(new URL("../src/formation/wasm/pkg/psfe_core_bg.wasm", import.meta.url));
    initSync(wasmBytes);
  });

  it("returns an explicit valid zero-satellite outcome for an empty request", () => {
    const result = JSON.parse(run_satellite_system_pipeline_json("{}"));
    expect(result.status).toBe("no-satellites");
    expect(result.satellites).toEqual([]);
    expect(result.massLedger).toMatchObject({
      satelliteCount: 0,
      totalSatelliteMassKg: 0,
      massSourcesRequireIndependentInputs: true
    });
  });

  it("preserves a rejected flyby instead of inventing a captured moon", () => {
    const result = JSON.parse(run_satellite_system_pipeline_json(JSON.stringify({
      satelliteCaptures: [{
        parentId: "saturn",
        input: {
          id: "fast-flyby",
          parentMassKg: 5.683e26,
          parentRadiusM: 5.823e7,
          parentSemiMajorAxisM: 1.43e12,
          stellarMassKg: 1.989e30,
          satelliteBulkDensityKgM3: 1500,
          incomingMassKg: 1e20,
          incomingPericenterM: 1.5e8,
          hyperbolicExcessSpeedMPerSecond: 100,
          dissipatedEnergyJ: 0
        }
      }]
    })));
    expect(result.satelliteCaptures).toHaveLength(1);
    expect(result.satelliteCaptures[0].captured).toBe(false);
    expect(result.satellites).toHaveLength(0);
    expect(result.massLedger.satelliteCount).toBe(0);
  });

  it("rejects a tidal request that does not reference a formed or captured satellite", () => {
    expect(() => run_satellite_system_pipeline_json(JSON.stringify({
      tidalEvolutions: [{
        id: "missing-moon",
        parentMassKg: 5.683e26,
        parentRadiusM: 5.823e7,
        parentSemiMajorAxisM: 1.43e12,
        stellarMassKg: 1.989e30,
        parentSpinAngularVelocityRadPerSecond: 1.6e-4,
        satelliteMassKg: 1e22,
        satelliteRadiusM: 1e6,
        satelliteSemiMajorAxisM: 2e8,
        satelliteBulkDensityKgM3: 1500,
        loveNumberK2: 0.39,
        tidalQualityFactorQ: 1e4,
        evolutionDurationSeconds: 1e13
      }]
    }))).toThrow(/unknown satellite ID/);
  });

  it("matches the TypeScript CPD reference on identical live-disk inputs", () => {
    const AU = 149_597_870_700;
    const YEAR = 365.25 * 24 * 60 * 60;
    const SOLAR_MASS = 1.98847e30;
    const JUPITER_MASS = 1.89813e27;
    const JUPITER_RADIUS = 6.9911e7;
    const edges = Array.from({ length: 81 }, (_, index) => 0.5 * AU + index / 80 * AU);
    const cells = edges.length - 1;
    const snapshot: DiskEvolutionSnapshot = {
      elapsedTimeSeconds: 1e6 * YEAR,
      gasMassKg: 1,
      planetAccretedGasKg: 0,
      planetesimalDustTransferredKg: 0,
      planetAccretedDustKg: 0,
      dustMassKg: 1,
      accretedGasKg: 0,
      accretedDustKg: 0,
      photoevaporatedGasKg: 0,
      photoevaporatedDustKg: 0,
      stellarAccretionRateKgPerSecond: 0,
      waterSnowLineRadiusM: 3 * AU,
      gasRadialFluxKgPerSecond: Array(cells).fill(0),
      gasSurfaceDensityKgM2: Array(cells).fill(1_000),
      dustSurfaceDensityKgM2: Array(cells).fill(10),
      temperatureK: Array(cells).fill(120),
      toomreQ: Array(cells).fill(10),
      pressureGradient: Array(cells).fill(-2),
      dustStokesNumber: Array(cells).fill(0.01),
      dustRadialVelocityMPerSecond: Array(cells).fill(0),
      gravitationallyUnstableCellCount: 0
    };
    const input = {
      stellarMassKg: SOLAR_MASS,
      radialEdgesM: edges,
      gasSnapshot: snapshot,
      diskLifetimeSeconds: 1e6 * YEAR,
      solidCaptureEfficiency: 0.5,
      planets: [{
        id: "jupiter",
        massKg: JUPITER_MASS,
        radiusM: JUPITER_RADIUS,
        semiMajorAxisM: AU,
        eccentricity: 0
      }]
    };
    const typescript = formCircumplanetarySatelliteSystems(input);
    const rust = runRustCircumplanetaryFormation(input);
    const relativeError = (a: number, b: number) => Math.abs(a - b) / Math.max(1, Math.abs(a));
    console.log("PSFE_CPD_PARITY_DIAGNOSTIC", JSON.stringify({
      typescript: {
        satelliteCount: typescript.satelliteCount,
        candidateAnnulusCount: typescript.planets[0].formation?.candidateAnnulusCount,
        rejectedByHillSpacingCount: typescript.planets[0].formation?.rejectedByHillSpacingCount,
        sourceAnnulusIndices: typescript.planets[0].satellites.map(moon => moon.sourceAnnulusIndex)
      },
      rust: {
        satelliteCount: rust.satelliteCount,
        candidateAnnulusCount: rust.planets[0].formation?.candidateAnnulusCount,
        rejectedByHillSpacingCount: rust.planets[0].formation?.rejectedByHillSpacingCount,
        sourceAnnulusIndices: rust.planets[0].satellites.map(moon => moon.sourceAnnulusIndex)
      }
    }));
    expect(rust.status).toBe(typescript.status);
    expect(rust.satelliteCount).toBe(typescript.satelliteCount);
    expect(relativeError(rust.totalFeedingZoneSolidMassKg, typescript.totalFeedingZoneSolidMassKg)).toBeLessThan(1e-10);
    expect(relativeError(rust.totalCapturedSolidMassKg, typescript.totalCapturedSolidMassKg)).toBeLessThan(1e-10);
    expect(relativeError(rust.totalSatelliteMassKg, typescript.totalSatelliteMassKg)).toBeLessThan(1e-10);
    expect(rust.planets[0].parentId).toBe(typescript.planets[0].parentId);
    expect(rust.planets[0].satelliteCount).toBe(typescript.planets[0].satelliteCount);
    expect(rust.planets[0].satellites.map(moon => moon.id))
      .toEqual(typescript.planets[0].satellites.map(moon => moon.id));
  });

});
