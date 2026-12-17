/**
 * PSFE — conserved material inventories for every modeled celestial body.
 *
 * Stores explicit material masses in physical reservoirs. It deliberately
 * does not guess elemental abundances from broad labels such as "silicates".
 */
export type MaterialReservoirKind =
  | "stellar-interior"
  | "stellar-atmosphere"
  | "solid-interior"
  | "gas-envelope"
  | "atmosphere"
  | "surface"
  | "ring"
  | "debris"
  | "other";

export type MaterialPhase = "solid" | "liquid" | "gas" | "plasma" | "mixed" | "unknown";

export interface MaterialComponentMass {
  id: string;
  massKg: number;
  phase: MaterialPhase;
}

export interface MaterialReservoirInput {
  id: string;
  kind: MaterialReservoirKind;
  massKg: number;
  components: readonly MaterialComponentMass[];
}

export interface MaterialReservoirSnapshot extends MaterialReservoirInput {
  components: readonly MaterialComponentMass[];
}

export interface BodyMaterialInventory {
  bodyId: string;
  totalMassKg: number;
  accountedMassKg: number;
  massConservationErrorKg: number;
  reservoirs: readonly MaterialReservoirSnapshot[];
  componentMassesKg: Readonly<Record<string, number>>;
  caveats: readonly string[];
}

export interface BodyMaterialInventoryInput {
  bodyId: string;
  totalMassKg: number;
  reservoirs: readonly MaterialReservoirInput[];
  relativeMassTolerance?: number;
}

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(name + " must be finite and positive.");
  }
}

function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) {
    throw new RangeError(name + " must be finite and non-negative.");
  }
}

/** Validates reservoir and component ledgers; never manufactures missing mass. */
export function createBodyMaterialInventory(
  input: BodyMaterialInventoryInput
): BodyMaterialInventory {
  if (!input.bodyId.trim()) throw new RangeError("bodyId must not be empty.");
  positive(input.totalMassKg, "totalMassKg");
  const tolerance = input.relativeMassTolerance ?? 1e-9;
  if (!Number.isFinite(tolerance) || tolerance < 0 || tolerance > 1e-3) {
    throw new RangeError("relativeMassTolerance must be between 0 and 1e-3.");
  }
  const ids = new Set<string>();
  const componentMassesKg: Record<string, number> = {};
  let accountedMassKg = 0;

  const reservoirs = input.reservoirs.map((reservoir) => {
    if (!reservoir.id.trim() || ids.has(reservoir.id)) {
      throw new RangeError("Reservoir IDs must be non-empty and unique.");
    }
    ids.add(reservoir.id);
    positive(reservoir.massKg, reservoir.id + ".massKg");
    if (reservoir.components.length === 0) {
      throw new RangeError(reservoir.id + " must contain at least one material component.");
    }
    const componentIds = new Set<string>();
    let componentTotal = 0;
    const components = reservoir.components.map((component) => {
      if (!component.id.trim() || componentIds.has(component.id)) {
        throw new RangeError(reservoir.id + " component IDs must be non-empty and unique.");
      }
      componentIds.add(component.id);
      nonNegative(component.massKg, reservoir.id + "." + component.id + ".massKg");
      componentTotal += component.massKg;
      componentMassesKg[component.id] = (componentMassesKg[component.id] ?? 0) + component.massKg;
      return Object.freeze({ ...component });
    });
    const componentError = componentTotal - reservoir.massKg;
    if (Math.abs(componentError) > tolerance * Math.max(1, reservoir.massKg)) {
      throw new RangeError(reservoir.id + " component masses do not close the reservoir mass.");
    }
    accountedMassKg += reservoir.massKg;
    return Object.freeze({ ...reservoir, components: Object.freeze(components) });
  });

  const massConservationErrorKg = accountedMassKg - input.totalMassKg;
  if (Math.abs(massConservationErrorKg) > tolerance * Math.max(1, input.totalMassKg)) {
    throw new RangeError("Material reservoirs do not close the body's total mass.");
  }
  return Object.freeze({
    bodyId: input.bodyId,
    totalMassKg: input.totalMassKg,
    accountedMassKg,
    massConservationErrorKg,
    reservoirs: Object.freeze(reservoirs),
    componentMassesKg: Object.freeze(componentMassesKg),
    caveats: Object.freeze([
      "This is a conserved material ledger, not by itself a mineral-physics, chemical-equilibrium or equation-of-state model.",
      "Component names are bookkeeping categories; elemental and isotopic abundances must be supplied by a physically resolved source model."
    ])
  });
}
