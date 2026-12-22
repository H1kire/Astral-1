/** Typed opt-in browser bridge for the Rust giant-impact/debris solver. */
export interface RustImpactBody {
  massKg: number;
  radiusM: number;
}
export interface RustGiantImpactRequest {
  id: string;
  target: RustImpactBody;
  impactor: RustImpactBody;
  relativeSpeedMps: number;
  impactParameterFraction: number;
  disruptionSpecificEnergyJPerKg: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  debrisBulkDensityKgM3: number;
  ejectaSpeedFractionOfEscape?: number | null;
}
export interface RustImpactOutcome {
  id: string;
  totalMassBeforeKg: number;
  reducedMassKg: number;
  mutualEscapeSpeedMps: number;
  impactSpecificEnergyJPerKg: number;
  disruptionEnergyRatio: number;
  impactAngularMomentumKgM2PerSecond: number;
  remnantMassKg: number;
  debrisMassKg: number;
  boundDebrisFraction: number;
  unboundDebrisMassKg: number;
  specificOrbitalEnergyJPerKg: number;
  specificAngularMomentumM2PerSecond: number;
  circularizationRadiusM: number | null;
  outcome: "low-energy-merger" | "partial-disruption" | "catastrophic-disruption";
  modelFidelity: "REDUCED_ORDER_NOT_SPH";
  caveats: string[];
}
export interface RustImpactDebrisSatellite {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  semiMajorAxisM: number;
  orbitalPeriodSeconds: number;
  specificOrbitalAngularMomentumM2PerSecond: number;
  origin: "giant-impact-debris";
}
export interface RustImpactDebrisSnapshot {
  id: string;
  hillRadiusM: number;
  stableOuterRadiusM: number;
  fluidRocheLimitM: number;
  circularizationRadiusM: number | null;
  initialDebrisMassKg: number;
  boundDebrisMassKg: number;
  unboundDebrisMassKg: number;
  reaccretedMassKg: number;
  ringMassKg: number;
  satelliteMassKg: number;
  residualDebrisMassKg: number;
  unstableDebrisMassKg: number;
  massConservationErrorKg: number;
  satellite: RustImpactDebrisSatellite | null;
  caveats: string[];
}
export interface RustGiantImpactResult {
  impact: RustImpactOutcome;
  satelliteFormation: RustImpactDebrisSnapshot;
}

/** Run the opt-in Rust implementation in a dedicated worker, not on the UI thread. */
export function runRustGiantImpactInWorker(
  request: RustGiantImpactRequest
): Promise<RustGiantImpactResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(new URL("./psfe-impact.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<
      | { ok: true; result: RustGiantImpactResult }
      | { ok: false; error: string }
    >) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE Rust impact worker failed.")));
    };
    worker.postMessage(request);
  });
}


/** One physical body supplied to the swept-sphere collision candidate detector. */
export interface RustCollisionBody {
  body: {
    id: string;
    massKg: number;
    positionM: [number, number, number];
    velocityMPerSecond: [number, number, number];
  };
  physicalRadiusM: number;
}

export interface RustSweptCollisionRequest {
  bodies: RustCollisionBody[];
  driftDurationSeconds: number;
}

export interface RustCollisionCandidate {
  bodyAId: string;
  bodyBId: string;
  bodyAMassKg: number;
  bodyBMassKg: number;
  bodyARadiusM: number;
  bodyBRadiusM: number;
  contactTimeSeconds: number;
  relativeSpeedMPerSecond: number;
  impactParameterFraction: number;
}

export interface RustSweptCollisionResult {
  driftDurationSeconds: number;
  candidates: RustCollisionCandidate[];
  caveats: string[];
}

/** Detect candidate contacts for one already timestep-resolved drift segment. */
export function detectRustSweptCollisionsInWorker(
  request: RustSweptCollisionRequest
): Promise<RustSweptCollisionResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(new URL("./psfe-collision.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<
      | { ok: true; result: RustSweptCollisionResult }
      | { ok: false; error: string }
    >) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE collision worker failed.")));
    };
    worker.postMessage(request);
  });
}


export interface RustCollisionAwareNBodyRequest {
  bodies: RustCollisionBody[];
  timeStepSeconds: number;
  steps: number;
}

export interface RustNBodySnapshot {
  elapsedTimeSeconds: number;
  stepsCompleted: number;
  bodies: RustCollisionBody["body"][];
  initialEnergyJ: number;
  finalEnergyJ: number;
  relativeEnergyError: number;
  initialAngularMomentumKgM2PerSecond: [number, number, number];
  finalAngularMomentumKgM2PerSecond: [number, number, number];
  initialLinearMomentumKgMPerSecond: [number, number, number];
  finalLinearMomentumKgMPerSecond: [number, number, number];
  caveats: string[];
}

export interface RustCollisionAwareNBodyResult {
  integration: RustNBodySnapshot;
  firstCollision: RustCollisionCandidate | null;
  haltedByCollision: boolean;
}

/** Run collision-aware N-body integration in a dedicated WASM worker. */
export function runRustCollisionAwareNBodyInWorker(
  request: RustCollisionAwareNBodyRequest
): Promise<RustCollisionAwareNBodyResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(new URL("./psfe-collision-nbody.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<
      | { ok: true; result: RustCollisionAwareNBodyResult }
      | { ok: false; error: string }
    >) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE collision-aware N-body worker failed.")));
    };
    worker.postMessage(request);
  });
}


/** Input for the explicit post-impact state transition. */
export interface RustPostImpactTransitionRequest {
  preImpactBodies: RustCollisionAwareNBodyRequest["bodies"][number]["body"][];
  impact: RustCollisionImpactClosureResult;
  remnantId: string;
  remnantRadiusM: number;
  satelliteBody?: RustCollisionAwareNBodyRequest["bodies"][number]["body"] | null;
}

export interface RustCollisionImpactClosureResult {
  collision: RustCollisionCandidate;
  impactAndSatellite: RustGiantImpactResult;
  couplingStatus: string;
  caveats: string[];
}

export interface RustPostImpactTransitionResult {
  bodies: RustCollisionAwareNBodyRequest["bodies"][number]["body"][];
  remnantId: string;
  remnantRadiusM: number;
  remnantMassKg: number;
  unresolvedDebrisMassKg: number;
  unresolvedDebrisVelocityMPerSecond: [number, number, number];
  totalMassBeforeKg: number;
  totalMassAfterIncludingDebrisKg: number;
  massConservationErrorKg: number;
  linearMomentumBeforeKgMPerSecond: [number, number, number];
  resolvedLinearMomentumAfterKgMPerSecond: [number, number, number];
  unresolvedDebrisLinearMomentumKgMPerSecond: [number, number, number];
  linearMomentumConservationErrorKgMPerSecond: [number, number, number];
  angularMomentumBeforeKgM2PerSecond: [number, number, number];
  orbitalAngularMomentumAfterKgM2PerSecond: [number, number, number];
  unresolvedAngularMomentumKgM2PerSecond: [number, number, number];
  energyBeforeJ: number;
  orbitalEnergyAfterJ: number;
  unresolvedEnergyDeltaJ: number;
  couplingStatus: string;
  caveats: string[];
}

/** Apply a validated collision closure and return a new N-body state plus unresolved ledgers. */
export function transitionRustPostImpactStateInWorker(
  request: RustPostImpactTransitionRequest
): Promise<RustPostImpactTransitionResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(new URL("./psfe-post-impact.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<
      | { ok: true; result: RustPostImpactTransitionResult }
      | { ok: false; error: string }
    >) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE post-impact worker failed.")));
    };
    worker.postMessage(request);
  });
}


/** Continue only a post-impact state whose full mass is already in resolved bodies. */
export interface RustPostImpactContinuationRequest {
  transition: RustPostImpactTransitionResult;
  timeStepSeconds: number;
  steps: number;
}

export interface RustPostImpactContinuationResult {
  integration: RustNBodySnapshot;
  totalMassBeforeKg: number;
  totalMassAfterKg: number;
  massConservationErrorKg: number;
  linearMomentumBeforeKgMPerSecond: [number, number, number];
  linearMomentumAfterKgMPerSecond: [number, number, number];
  linearMomentumConservationErrorKgMPerSecond: [number, number, number];
  unresolvedDebrisMassKg: number;
  caveats: string[];
}

/** Run validated post-impact N-body continuation in a dedicated WASM worker. */
export function continueRustPostImpactNBodyInWorker(
  request: RustPostImpactContinuationRequest
): Promise<RustPostImpactContinuationResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(new URL("./psfe-post-impact-continuation.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<
      | { ok: true; result: RustPostImpactContinuationResult }
      | { ok: false; error: string }
    >) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE post-impact continuation worker failed.")));
    };
    worker.postMessage(request);
  });
}
