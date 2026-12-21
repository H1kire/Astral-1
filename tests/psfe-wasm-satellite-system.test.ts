import { beforeAll, describe, expect, it } from "vitest";
// @ts-expect-error -- Node built-ins are used only by this Vitest test, not by the browser app.
import { readFileSync } from "node:fs";
import { initSync, run_satellite_system_pipeline_json } from "../src/formation/wasm/pkg/psfe_core.js";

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
      massSourcesAreIndependent: true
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
});
