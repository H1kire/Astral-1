/**
 * PSFE — Stage 10D.47: global planetary-interaction orchestration.
 *
 * This is the integration boundary between the formation engine and the five
 * interaction solvers. It consumes explicit event records from upstream
 * collision/encounter/environment solvers; it never invents events or energy
 * losses. Every result is archived by runPlanetaryFormation.
 */
import {
  simulateGiantImpactAndSatellite,
  type GiantImpactInput,
  type GiantImpactSatelliteResult
} from "./giant-impact-formation";
import {
  evaluateGravitationalCapture,
  type GravitationalCaptureInput,
  type GravitationalCaptureResult
} from "./gravitational-capture";
import {
  evaluatePlanetaryCapture,
  type PlanetaryCaptureInput,
  type PlanetaryCaptureResult
} from "./planetary-capture";
import {
  accreteCircumplanetaryDisk,
  type CircumplanetaryAccretionInput,
  type CircumplanetaryAccretionResult
} from "./circumplanetary-disk-accretion";
import {
  evolveCircumplanetaryDisk,
  type CircumplanetaryDiskEvolutionInput,
  type CircumplanetaryDiskEvolutionResult
} from "./circumplanetary-disk-evolution";

export interface PlanetaryInteractionInputs {
  giantImpacts?: readonly GiantImpactInput[];
  gravitationalCaptures?: readonly GravitationalCaptureInput[];
  planetaryCaptures?: readonly PlanetaryCaptureInput[];
  circumplanetaryAccretion?: readonly CircumplanetaryAccretionInput[];
  circumplanetaryEvolution?: readonly CircumplanetaryDiskEvolutionInput[];
}
export interface PlanetaryInteractionPipelineResult {
  eventCount: number;
  giantImpacts: readonly GiantImpactSatelliteResult[];
  gravitationalCaptures: readonly GravitationalCaptureResult[];
  planetaryCaptures: readonly PlanetaryCaptureResult[];
  circumplanetaryAccretion: readonly CircumplanetaryAccretionResult[];
  circumplanetaryEvolution: readonly CircumplanetaryDiskEvolutionResult[];
  satelliteCount: number;
  capturedSmallBodyCount: number;
  capturedPlanetCount: number;
  survivingDiskCount: number;
  depletedDiskCount: number;
}
export function runPlanetaryInteractionPipeline(
  input: PlanetaryInteractionInputs = {}
): PlanetaryInteractionPipelineResult {
  const giantImpacts = (input.giantImpacts ?? []).map(simulateGiantImpactAndSatellite);
  const gravitationalCaptures = (input.gravitationalCaptures ?? []).map(evaluateGravitationalCapture);
  const planetaryCaptures = (input.planetaryCaptures ?? []).map(evaluatePlanetaryCapture);
  const circumplanetaryAccretion = (input.circumplanetaryAccretion ?? []).map(accreteCircumplanetaryDisk);
  const circumplanetaryEvolution = (input.circumplanetaryEvolution ?? []).map(evolveCircumplanetaryDisk);
  const eventCount = giantImpacts.length + gravitationalCaptures.length +
    planetaryCaptures.length + circumplanetaryAccretion.length + circumplanetaryEvolution.length;
  return Object.freeze({
    eventCount,
    giantImpacts: Object.freeze(giantImpacts),
    gravitationalCaptures: Object.freeze(gravitationalCaptures),
    planetaryCaptures: Object.freeze(planetaryCaptures),
    circumplanetaryAccretion: Object.freeze(circumplanetaryAccretion),
    circumplanetaryEvolution: Object.freeze(circumplanetaryEvolution),
    satelliteCount: giantImpacts.filter(result => result.satelliteFormation.satellite !== null).length,
    capturedSmallBodyCount: gravitationalCaptures.filter(result => result.captured).length,
    capturedPlanetCount: planetaryCaptures.filter(result => result.captured).length,
    survivingDiskCount: circumplanetaryEvolution.filter(result => result.state === "surviving").length,
    depletedDiskCount: circumplanetaryEvolution.filter(result => result.state === "depleted").length
  });
}
