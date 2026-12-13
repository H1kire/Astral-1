import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";

const solarDisk = (overrides: Record<string, number> = {}) => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30, stellarLuminosityW: 3.828e26, stellarRadiusM: 6.957e8,
  diskMassKg: 0.03 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT, outerRadiusM: 100 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 30 * ASTRONOMICAL_UNIT, ...overrides
});

describe("PSFE protoplanetary disk foundation", () => {
  it("splits total disk mass into gas and dust consistently", () => {
    const disk = solarDisk();
    expect(disk.gasMassKg + disk.dustMassKg).toBeCloseTo(disk.input.diskMassKg, 5);
    expect(disk.effectiveGasToDustRatio).toBeCloseTo(100, 10);
    expect(disk.dustMassKg / disk.gasMassKg).toBeCloseTo(0.01, 10);
  });
  it("increases the solid inventory with metallicity", () => {
    const solar = solarDisk(), metalRich = solarDisk({ metallicityDex: 0.5 }), metalPoor = solarDisk({ metallicityDex: -0.5 });
    expect(metalRich.dustMassKg).toBeGreaterThan(solar.dustMassKg);
    expect(metalPoor.dustMassKg).toBeLessThan(solar.dustMassKg);
  });
  it("normalizes radial surface density and produces a decreasing tapered profile", () => {
    const disk = solarDisk(), grid = disk.summary.radialGrid;
    const samples = grid.map(radius => disk.surfaceDensityAt(radius));
    expect(samples.every(sample => sample.gasKgM2 > 0 && sample.dustKgM2 > 0)).toBe(true);
    expect(samples[0].gasKgM2).toBeGreaterThan(samples[samples.length - 1].gasKgM2);
    expect(samples[0].dustKgM2).toBeGreaterThan(samples[samples.length - 1].dustKgM2);
  });
  it("produces finite vertical structure, pressure and orbital speeds", () => {
    const state = solarDisk().stateAt(ASTRONOMICAL_UNIT);
    const values = [state.temperatureK, state.gasSurfaceDensityKgM2, state.dustSurfaceDensityKgM2,
      state.gasMidplaneDensityKgM3, state.dustMidplaneDensityKgM3, state.midplanePressurePa,
      state.soundSpeedMPerSecond, state.keplerianVelocityMPerSecond, state.gasOrbitalVelocityMPerSecond,
      state.gasScaleHeightM, state.dustScaleHeightM, state.angularFrequencyPerSecond,
      state.toomreQ];
    expect(values.every(value => Number.isFinite(value) && value > 0)).toBe(true);
    expect(Number.isFinite(state.pressureGradient)).toBe(true);
    expect(state.pressureGradient).toBeLessThan(0);
    expect(state.gasScaleHeightM).toBeGreaterThan(state.dustScaleHeightM);
    expect(state.gasOrbitalVelocityMPerSecond).toBeLessThan(state.keplerianVelocityMPerSecond);
  });
  it("adds viscous heating when stellar accretion is non-zero", () => {
    const irradiated = solarDisk().stateAt(ASTRONOMICAL_UNIT);
    const accreting = solarDisk({ accretionRateKgPerSecond: 1e-7 * 1.98847e30 / (365.25 * 86400) }).stateAt(ASTRONOMICAL_UNIT);
    expect(accreting.viscousTemperatureK).toBeGreaterThan(0);
    expect(accreting.temperatureK).toBeGreaterThan(irradiated.temperatureK);
  });
  it("locates the water snow line and changes condensed composition across it", () => {
    const disk = solarDisk(), snowLine = disk.summary.waterSnowLineRadiusM;
    expect(snowLine).not.toBeNull();
    const inner = disk.stateAt(snowLine! * 0.8), outer = disk.stateAt(snowLine! * 1.2);
    expect(inner.isInsideWaterSnowLine).toBe(true);
    expect(outer.isInsideWaterSnowLine).toBe(false);
    expect(inner.composition.solids.waterIce).toBe(0);
    expect(outer.composition.solids.waterIce).toBeGreaterThan(0);
  });
  it("calculates Toomre Q and flags gravitationally unstable regions", () => {
    const lowMass = solarDisk({ diskMassKg: 0.001 * 1.98847e30 });
    const massive = solarDisk({ diskMassKg: 0.2 * 1.98847e30 });
    expect(lowMass.stateAt(10 * ASTRONOMICAL_UNIT).toomreQ)
      .toBeGreaterThan(massive.stateAt(10 * ASTRONOMICAL_UNIT).toomreQ);
    expect(massive.stateAt(10 * ASTRONOMICAL_UNIT).isGravitationallyUnstable)
      .toBe(massive.stateAt(10 * ASTRONOMICAL_UNIT).toomreQ < 1);
  });
  it("rejects invalid stellar, disk and radial parameters", () => {
    expect(() => solarDisk({ stellarMassKg: 0 })).toThrow(RangeError);
    expect(() => solarDisk({ innerRadiusM: 110 * ASTRONOMICAL_UNIT })).toThrow(RangeError);
    expect(() => solarDisk({ surfaceDensityExponent: 2 })).toThrow(RangeError);
    expect(() => solarDisk({ metallicityDex: 2 })).toThrow(RangeError);
    expect(() => solarDisk().stateAt(0)).toThrow(RangeError);
  });
  it("keeps input, summary and radial grid immutable", () => {
    const disk = solarDisk();
    expect(Object.isFrozen(disk.input)).toBe(true);
    expect(Object.isFrozen(disk.summary)).toBe(true);
    expect(Object.isFrozen(disk.summary.radialGrid)).toBe(true);
  });
});
