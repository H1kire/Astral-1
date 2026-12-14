import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { ProtoplanetaryDiskEvolution } from "../src/formation/disk-evolution";
import { evolveDustGrowth } from "../src/formation/dust-growth";
import { evolvePebbleAccretion } from "../src/formation/pebble-accretion";
import type { FormedEmbryo } from "../src/formation/embryo-accretion";

const makeDisk = () => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30,
  stellarLuminosityW: 3.828e26,
  stellarRadiusM: 6.957e8,
  diskMassKg: 0.02 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
  outerRadiusM: 80 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 25 * ASTRONOMICAL_UNIT,
  alphaViscosity: 1e-3,
  dustStokesNumber: 1e-2
});
const makeEmbryo = (massKg = 1e25): FormedEmbryo => ({
  id: "embryo-pebble",
  semiMajorAxisM: 5 * ASTRONOMICAL_UNIT,
  massKg,
  physicalRadiusM: 1e6,
  eccentricity: 0.01,
  inclinationRad: 0.005,
  accretedMassKg: 0,
  feedingZoneMassKg: 1e24,
  isolationMassEstimateKg: 2e25,
  feedingZoneDepletionFraction: 0
});

describe("PSFE stage 10D-1 pebble accretion", () => {
  it("accretes from live annuli, respects pebble isolation and conserves dust", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk);
    const initial = evolution.snapshot();
    const growth = evolveDustGrowth(disk, initial, 1e7);
    const result = evolvePebbleAccretion(
      disk, evolution, growth, [makeEmbryo()], 1e8, { maximumSubsteps: 32 }
    );
    expect(result.totalAccretedPebbleMassKg).toBeGreaterThan(0);
    expect(result.remainingPebbleMassKg).toBeLessThan(result.initialPebbleMassKg);
    expect(Math.abs(result.massConservationErrorKg) /
      result.initialPebbleMassKg).toBeLessThan(1e-12);
    expect(Math.abs(result.diskDustMassConservationErrorKg) /
      result.initialPebbleMassKg).toBeLessThan(1e-12);
    expect(result.bodies[0].massKg).toBeGreaterThan(makeEmbryo().massKg);
    expect(result.bodies[0].massKg)
      .toBeLessThanOrEqual(result.bodies[0].pebbleIsolationMassKg * (1 + 1e-10));
  });

  it("does not accrete beyond an already reached isolation mass", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk);
    const growth = evolveDustGrowth(disk, evolution.snapshot(), 1e7);
    const embryo = makeEmbryo(1e28);
    const result = evolvePebbleAccretion(
      disk, evolution, growth, [embryo], 1e8, { maximumSubsteps: 8 }
    );
    expect(result.totalAccretedPebbleMassKg).toBe(0);
    expect(result.bodies[0].massKg).toBe(embryo.massKg);
  });

  it("shares a finite dust annulus between nearby embryos without overdrawing it", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk);
    const growth = evolveDustGrowth(disk, evolution.snapshot(), 1e7);
    const first = makeEmbryo(1e25);
    const second = {
      ...makeEmbryo(1.2e25),
      id: "embryo-pebble-2",
      semiMajorAxisM: 5.01 * ASTRONOMICAL_UNIT
    };
    const result = evolvePebbleAccretion(
      disk, evolution, growth, [first, second], 1e8, { maximumSubsteps: 32 }
    );
    expect(result.totalAccretedPebbleMassKg).toBeLessThanOrEqual(
      result.initialPebbleMassKg
    );
    expect(Math.abs(result.massConservationErrorKg) /
      result.initialPebbleMassKg).toBeLessThan(1e-12);
    expect(result.bodies.every(body => body.pebbleAccretedMassKg >= 0)).toBe(true);
  });

  it("uses the smooth disk pressure gradient for isolation mass, not a synthetic trap slope", () => {
    const disk = makeDisk();
    const smoothEvolution = new ProtoplanetaryDiskEvolution(disk);
    const trappedEvolution = new ProtoplanetaryDiskEvolution(disk, {
      pressureBumps: [{
        radiusM: 5 * ASTRONOMICAL_UNIT,
        widthM: 0.15 * ASTRONOMICAL_UNIT,
        amplitude: 4.5
      }]
    });
    const growth = evolveDustGrowth(disk, smoothEvolution.snapshot(), 1e7);
    const trappedGrowth = evolveDustGrowth(disk, trappedEvolution.snapshot(), 1e7);
    const smooth = evolvePebbleAccretion(
      disk, smoothEvolution, growth, [makeEmbryo()], 1e8, { maximumSubsteps: 8 }
    );
    const trapped = evolvePebbleAccretion(
      disk, trappedEvolution, trappedGrowth, [makeEmbryo()], 1e8, { maximumSubsteps: 8 }
    );
    expect(trapped.bodies[0].pebbleIsolationMassKg)
      .toBeCloseTo(smooth.bodies[0].pebbleIsolationMassKg, 8);
  });
});
