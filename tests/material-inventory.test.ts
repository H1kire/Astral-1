import { describe, expect, it } from "vitest";
import { createBodyMaterialInventory } from "../src/formation/material-inventory";

describe("conserved celestial-body material inventories", () => {
  it("closes solid-interior and atmosphere reservoirs without losing component masses", () => {
    const inventory = createBodyMaterialInventory({
      bodyId: "planet-1",
      totalMassKg: 100,
      reservoirs: [
        {
          id: "solid-interior",
          kind: "solid-interior",
          massKg: 80,
          components: [
            { id: "iron", massKg: 24, phase: "solid" },
            { id: "silicates", massKg: 40, phase: "solid" },
            { id: "water-ice", massKg: 12, phase: "mixed" },
            { id: "carbonaceous", massKg: 4, phase: "solid" }
          ]
        },
        {
          id: "atmosphere",
          kind: "atmosphere",
          massKg: 20,
          components: [
            { id: "hydrogen-helium", massKg: 10, phase: "gas" },
            { id: "water-vapour", massKg: 4, phase: "gas" },
            { id: "carbon-dioxide", massKg: 4, phase: "gas" },
            { id: "nitrogen", massKg: 2, phase: "gas" }
          ]
        }
      ]
    });
    expect(inventory.accountedMassKg).toBe(100);
    expect(inventory.massConservationErrorKg).toBe(0);
    expect(inventory.componentMassesKg.iron).toBe(24);
    expect(inventory.componentMassesKg["hydrogen-helium"]).toBe(10);
  });

  it("accepts zero-abundance components without inventing material", () => {
    const inventory = createBodyMaterialInventory({
      bodyId: "dry-planet",
      totalMassKg: 100,
      reservoirs: [{
        id: "solid-interior",
        kind: "solid-interior",
        massKg: 100,
        components: [
          { id: "iron", massKg: 30, phase: "solid" },
          { id: "silicates", massKg: 70, phase: "solid" },
          { id: "water-ice", massKg: 0, phase: "mixed" }
        ]
      }]
    });
    expect(inventory.massConservationErrorKg).toBe(0);
    expect(inventory.componentMassesKg["water-ice"]).toBe(0);
  });

  it("rejects a reservoir whose components do not sum to its mass", () => {
    expect(() => createBodyMaterialInventory({
      bodyId: "planet-2",
      totalMassKg: 100,
      reservoirs: [{
        id: "interior",
        kind: "solid-interior",
        massKg: 100,
        components: [{ id: "iron", massKg: 99, phase: "solid" }]
      }]
    })).toThrow(/component masses/);
  });

  it("rejects missing mass rather than silently normalizing the inventory", () => {
    expect(() => createBodyMaterialInventory({
      bodyId: "planet-3",
      totalMassKg: 100,
      reservoirs: [{
        id: "interior",
        kind: "solid-interior",
        massKg: 90,
        components: [{ id: "silicates", massKg: 90, phase: "solid" }]
      }]
    })).toThrow(/total mass/);
  });
});
