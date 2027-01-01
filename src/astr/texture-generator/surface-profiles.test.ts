import { describe, expect, it } from "vitest";
import { classifySurface, sampleSurface, surfaceBumpScale } from "./index";

const body = (id: string, massKg = 1e22, radiusM = 1e6) => ({ id, massKg, radiusM });

describe("planetary surface families", () => {
  it("classifies Io as a rocky silicate/sulfur world, not an icy moon", () => {
    expect(classifySurface(body("io"))).toBe("rocky");
  });

  it("keeps distinct icy moons in the icy family while using body-specific geology", () => {
    for (const id of ["europa", "ganymede", "callisto", "enceladus", "triton"]) {
      expect(classifySurface(body(id))).toBe("icy");
    }
  });

  it("retains Titan's icy substrate and its separately modelled dense atmosphere", () => {
    expect(classifySurface(body("titan"))).toBe("icy");
  });

  it("does not regress the gas and ice giants", () => {
    expect(classifySurface(body("jupiter", 1.898e27, 6.9911e7))).toBe("gas-giant");
    expect(classifySurface(body("neptune", 1.024e26, 2.4622e7))).toBe("ice-giant");
  });
  it("produces deterministic but visibly varied satellite terrain rather than uniform banding", () => {
    const directions = [
      [1, 0, 0], [0, 1, 0], [0, 0, 1], [-1, 0, 0],
      [0.577, 0.577, 0.577], [-0.577, 0.577, 0.577], [0.577, -0.577, 0.577],
      [0.577, 0.577, -0.577]
    ] as const;
    const bodies = ["io", "europa", "ganymede", "callisto", "titan", "miranda", "tethys", "phobos", "deimos", "amalthea", "mimas", "hyperion", "charon"];
    for (const id of bodies) {
      const samples = directions.map(([x, y, z]) => sampleSurface("icy", id, x, y, z, 0x123456, true));
      const colors = new Set(samples.map(sample => sample.color.map(channel => Math.round(channel * 1000)).join(":")));
      const heights = samples.map(sample => sample.height);
      expect(colors.size, id + " should have spatially varied albedo").toBeGreaterThan(3);
      expect(Math.max(...heights) - Math.min(...heights), id + " should have non-flat relief").toBeGreaterThan(0.015);
      expect(samples.every(sample => sample.color.every(channel => channel >= 0 && channel <= 1) && Math.max(...sample.color) > 0.12), id + " should avoid crushed-black and invalid albedo").toBe(true);
    }
    const repeat = sampleSurface("icy", "europa", 0.577, 0.577, 0.577, 0x123456, true);
    expect(repeat).toEqual(sampleSurface("icy", "europa", 0.577, 0.577, 0.577, 0x123456, true));
  });

  it("gives Io, Europa and the Moon rich non-black albedo and multiscale relief", () => {
    const ids = ["io", "europa", "moon"];
    for (const id of ids) {
      const samples = Array.from({ length: 32 }, (_, index) => {
        const y = 1 - 2 * (index + 0.5) / 32;
        const radius = Math.sqrt(1 - y * y);
        const angle = index * 2.399963229728653;
        return sampleSurface("rocky", id, Math.cos(angle) * radius, y, Math.sin(angle) * radius, 0x51a7, true);
      });
      const heights = samples.map(sample => sample.height);
      expect(samples.every(sample => sample.color.every(channel => channel >= 0 && channel <= 1) && Math.max(...sample.color) > 0.15), id + " should retain readable mineral/ice colors").toBe(true);
      expect(new Set(samples.map(sample => sample.color.map(channel => Math.round(channel * 255)).join(","))).size, id + " should have a varied albedo map").toBeGreaterThan(12);
      expect(Math.max(...heights) - Math.min(...heights), id + " should contain visible relief variation").toBeGreaterThan(0.025);
    }
  });

  it("uses distinct terrain relief scales instead of one generic moon value", () => {
    expect(surfaceBumpScale(body("io"))).not.toBe(surfaceBumpScale(body("europa")));
    expect(surfaceBumpScale(body("phobos"))).toBeGreaterThan(surfaceBumpScale(body("ganymede")));
    expect(surfaceBumpScale(body("jupiter"))).toBeLessThan(surfaceBumpScale(body("moon")));
  });

});
