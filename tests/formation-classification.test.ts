import { describe, expect, it } from "vitest";
import {
  EARTH_MASS_KG,
  classifyPlanet,
  type PlanetClassificationInput
} from "../src/formation/planet-classification";

function body(overrides: Partial<PlanetClassificationInput> = {}): PlanetClassificationInput {
  return {
    id: "planet-1",
    massKg: EARTH_MASS_KG,
    physicalRadiusM: 6.371e6,
    semiMajorAxisM: 1.496e11,
    equilibriumTemperatureK: 255,
    gasEnvelopeMassFraction: 0,
    solidComposition: { iron: 0.2, silicates: 0.65, waterIce: 0.1, carbonaceous: 0.05 },
    ...overrides
  };
}

describe("PSFE stage 5 planetary classification", () => {
  it("classifies refractory terrestrial and iron-rich Mercury-like bodies", () => {
    expect(classifyPlanet(body()).classification).toBe("rocky");
    expect(classifyPlanet(body({
      solidComposition: { iron: 0.65, silicates: 0.25, waterIce: 0.05, carbonaceous: 0.05 }
    })).classification).toBe("mercury-like");
  });

  it("classifies solid-dominated high-mass planets as super-Earths", () => {
    expect(classifyPlanet(body({ massKg: 5 * EARTH_MASS_KG })).classification).toBe("super-earth");
  });

  it("distinguishes water-rich and volatile-rich ice worlds", () => {
    expect(classifyPlanet(body({
      solidComposition: { iron: 0.1, silicates: 0.2, waterIce: 0.6, carbonaceous: 0.1 }
    })).classification).toBe("ocean-world-candidate");
    expect(classifyPlanet(body({
      solidComposition: { iron: 0.1, silicates: 0.3, waterIce: 0.3, carbonaceous: 0.3 }
    })).classification).toBe("icy-world");
  });

  it("distinguishes mini-Neptunes, ice giants and gas giants by mass, envelope and solids", () => {
    expect(classifyPlanet(body({
      massKg: 8 * EARTH_MASS_KG,
      gasEnvelopeMassFraction: 0.05
    })).classification).toBe("mini-neptune");
    expect(classifyPlanet(body({
      massKg: 15 * EARTH_MASS_KG,
      gasEnvelopeMassFraction: 0.08,
      solidComposition: { iron: 0.08, silicates: 0.27, waterIce: 0.5, carbonaceous: 0.15 }
    })).classification).toBe("ice-giant");
    expect(classifyPlanet(body({
      massKg: 100 * EARTH_MASS_KG,
      gasEnvelopeMassFraction: 0.7
    })).classification).toBe("gas-giant");
  });

  it("labels small icy bodies as candidates rather than claiming confirmed dwarf planets", () => {
    const result = classifyPlanet(body({
      massKg: 0.03 * EARTH_MASS_KG,
      solidComposition: { iron: 0.05, silicates: 0.25, waterIce: 0.5, carbonaceous: 0.2 }
    }));
    expect(result.classification).toBe("dwarf-planet-candidate");
    expect(result.confidence).toBe("low");
    expect(result.caveats.some(note => note.includes("Hydrostatic equilibrium"))).toBe(true);
  });

  it("is deterministic and returns transparent rationale and diagnostics", () => {
    const input = body({ massKg: 3 * EARTH_MASS_KG });
    expect(classifyPlanet(input)).toEqual(classifyPlanet(input));
    const result = classifyPlanet(input);
    expect(result.rationale.length).toBeGreaterThan(0);
    expect(result.bulkDensityKgM3).toBeGreaterThan(0);
    expect(result.massEarth).toBeCloseTo(3);
  });

  it("rejects invalid physical inputs and non-normalized composition", () => {
    expect(() => classifyPlanet(body({ massKg: 0 }))).toThrow(RangeError);
    expect(() => classifyPlanet(body({ gasEnvelopeMassFraction: 1.1 }))).toThrow(RangeError);
    expect(() => classifyPlanet(body({
      solidComposition: { iron: 0.2, silicates: 0.2, waterIce: 0.2, carbonaceous: 0.2 }
    }))).toThrow(RangeError);
  });

  it("flags extreme thermal/structural inputs instead of silently hiding them", () => {
    const result = classifyPlanet(body({
      equilibriumTemperatureK: 1500,
      solidComposition: { iron: 0.1, silicates: 0.2, waterIce: 0.6, carbonaceous: 0.1 }
    }));
    expect(result.caveats.some(note => note.includes("volatile loss"))).toBe(true);
    expect(result.confidence).toBe("low");
  });
});
