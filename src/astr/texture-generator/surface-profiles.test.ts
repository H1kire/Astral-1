import { describe, expect, it } from "vitest";
import { classifySurface, surfaceBumpScale } from "./index";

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
  it("uses distinct terrain relief scales instead of one generic moon value", () => {
    expect(surfaceBumpScale(body("io"))).not.toBe(surfaceBumpScale(body("europa")));
    expect(surfaceBumpScale(body("phobos"))).toBeGreaterThan(surfaceBumpScale(body("ganymede")));
    expect(surfaceBumpScale(body("jupiter"))).toBeLessThan(surfaceBumpScale(body("moon")));
  });

});
