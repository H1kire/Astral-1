/**
 * PSFE — Stage 9C: reproducible formation archive.
 * Stores the seed, complete stage snapshots and terminal system together.
 * The checksum detects accidental archive changes; it is not cryptographic.
 */
import type { FinalizedPlanetarySystem } from "./system-finalization";

export interface FormationArchiveInput<TStages extends Record<string, unknown>> {
  seed: string;
  modelVersion: string;
  endpointAgeSeconds: number;
  finalizedSystem: FinalizedPlanetarySystem;
  /** Complete stage 1–8 snapshots/history supplied by the formation orchestrator. */
  stageSnapshots: TStages;
}
export interface FormationArchivePayload<TStages extends Record<string, unknown>> {
  schemaVersion: 1;
  seed: string;
  modelVersion: string;
  endpointAgeSeconds: number;
  finalizedSystem: FinalizedPlanetarySystem;
  stageSnapshots: TStages;
}
export interface FormationArchive<TStages extends Record<string, unknown>> {
  payload: FormationArchivePayload<TStages>;
  checksumFnv1a32: string;
  serializedByteLength: number;
}

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function canonicalize(value: unknown, ancestors: Set<object>): unknown {
  if (value === null || typeof value === "string" || typeof value === "boolean") return value;
  if (typeof value === "number") {
    if (!Number.isFinite(value)) throw new RangeError("Formation archive cannot contain non-finite numbers.");
    return value;
  }
  if (typeof value !== "object") {
    throw new RangeError("Formation archive contains a non-JSON value.");
  }
  if (ancestors.has(value)) throw new RangeError("Formation archive cannot contain circular references.");
  ancestors.add(value);
  let result: unknown;
  if (Array.isArray(value)) {
    result = value.map(item => canonicalize(item, ancestors));
  } else {
    const prototype = Object.getPrototypeOf(value);
    if (prototype !== Object.prototype && prototype !== null) {
      throw new RangeError("Formation archive only supports plain objects and arrays.");
    }
    const record = value as Record<string, unknown>;
    const sorted: Record<string, unknown> = {};
    for (const key of Object.keys(record).sort()) {
      if (record[key] === undefined) {
        throw new RangeError(`Formation archive field "${key}" is undefined.`);
      }
      sorted[key] = canonicalize(record[key], ancestors);
    }
    result = sorted;
  }
  ancestors.delete(value);
  return result;
}

export function serializeFormationArchive(value: unknown): string {
  const serialized = JSON.stringify(canonicalize(value, new Set<object>()));
  if (serialized === undefined) {
    throw new RangeError("Formation archive could not be serialized to JSON.");
  }
  return serialized;
}

function checksum(text: string): string {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(16).padStart(8, "0");
}

/**
 * Packages full historical snapshots and final output into a deterministic,
 * JSON-safe archive. Identical seed + model version + stage data yield the
 * same canonical JSON and checksum.
 */
export function createFormationArchive<TStages extends Record<string, unknown>>(
  input: FormationArchiveInput<TStages>
): FormationArchive<TStages> {
  if (!input.seed.trim()) throw new RangeError("seed must not be empty.");
  if (!input.modelVersion.trim()) throw new RangeError("modelVersion must not be empty.");
  positive(input.endpointAgeSeconds, "endpointAgeSeconds");
  if (Math.abs(input.endpointAgeSeconds - input.finalizedSystem.endpointAgeSeconds) >
      Math.max(1, input.endpointAgeSeconds * 1e-12)) {
    throw new RangeError("Archive endpoint age must match the finalized system.");
  }
  if (Object.keys(input.stageSnapshots).length === 0) {
    throw new RangeError("At least one formation-stage snapshot is required.");
  }
  const payload: FormationArchivePayload<TStages> = {
    schemaVersion: 1,
    seed: input.seed,
    modelVersion: input.modelVersion,
    endpointAgeSeconds: input.endpointAgeSeconds,
    finalizedSystem: input.finalizedSystem,
    stageSnapshots: input.stageSnapshots
  };
  const serialized = serializeFormationArchive(payload);
  return Object.freeze({
    payload: Object.freeze(payload),
    checksumFnv1a32: checksum(serialized),
    serializedByteLength: new TextEncoder().encode(serialized).length
  });
}

/**
 * Serializes an archive payload in canonical key order. Callers can persist
 * this JSON in IndexedDB or export it through their own storage layer.
 */
export function exportFormationArchive<TStages extends Record<string, unknown>>(
  archive: FormationArchive<TStages>
): string {
  const payload = serializeFormationArchive(archive.payload);
  if (checksum(payload) !== archive.checksumFnv1a32) {
    throw new RangeError("Formation archive checksum mismatch; payload was modified.");
  }
  return payload;
}
