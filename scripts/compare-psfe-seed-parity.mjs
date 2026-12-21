import fs from "node:fs";

const logPath = process.argv[2] ?? "psfe-seed-parity.log";
const log = fs.readFileSync(logPath, "utf8");
function report(prefix) {
  const line = log.split(/\r?\n/).find(value => value.includes(prefix));
  if (!line) throw new Error("Missing report line: " + prefix);
  const start = line.indexOf(prefix) + prefix.length;
  return JSON.parse(line.slice(start));
}
const rust = report("PSFE_RUST_SEED_PARITY_REPORT=");
const ts = report("PSFE_TS_SEED_PARITY_REPORT=");
const rustStages = Object.fromEntries((rust.stageSnapshots ?? []).map(x => [x.stage, x.snapshot]));
const failures = [];
const results = [];
const pct = (a, b) => Math.abs(a - b) / Math.max(Math.abs(b), 1e-300) * 100;
function check(name, actual, expected, tolerancePct) {
  if (!Number.isFinite(actual) || !Number.isFinite(expected)) {
    failures.push(name + ": missing/non-finite value (Rust=" + actual + ", TS=" + expected + ")");
    results.push({name, error:"missing"});
    return;
  }
  const errorPct = pct(actual, expected);
  const pass = errorPct <= tolerancePct;
  results.push({name,errorPct,tolerancePct,pass});
  if (!pass) failures.push(name + ": " + errorPct.toExponential(4) + "% > " + tolerancePct + "% (Rust=" + actual + ", TS=" + expected + ")");
}
function exact(name, actual, expected) {
  const pass = actual === expected;
  results.push({name,actual,expected,pass});
  if (!pass) failures.push(name + ": Rust=" + actual + ", TS=" + expected + " (exact match required)");
}
function mapById(items) { return new Map((items ?? []).map(item => [item.id ?? item.parentId, item])); }
function compareBodies(name, rustItems, tsItems, rustField, tsField, tolerance) {
  const r = mapById(rustItems), t = mapById(tsItems);
  const ids = [...new Set([...r.keys(), ...t.keys()])].sort();
  for (const id of ids) {
    if (!r.has(id) || !t.has(id)) {
      failures.push(name + "/" + id + ": body missing in " + (r.has(id) ? "TypeScript" : "Rust"));
      continue;
    }
    check(name + "/" + id, r.get(id)[rustField], t.get(id)[tsField], tolerance);
  }
}
exact("planet count", rust.summary?.planetCount, ts.summary?.planetCount);
check("total solid inventory after planetesimal accretion",
  (rustStages["solid-accretion"]?.totalEmbryoMassKg ?? NaN)
    + (rustStages["solid-accretion"]?.remainingPlanetesimalMassKg ?? NaN),
  (ts.stages?.embryoAccretion?.totalEmbryoMassKg ?? NaN)
    + (ts.stages?.embryoAccretion?.remainingPlanetesimalMassKg ?? NaN), 0.01);

const rustPebble = rustStages["pebble-accretion"];
const tsGas = ts.stages?.gasCoupling;
check("total captured pebble mass", rustPebble?.capturedPebbleMassKg,
  tsGas?.capturedPebbleMassKg, 0.1);
check("global gas flow budget", rustPebble?.globalDiskFlowBudgetKg,
  tsGas?.globalDiskFlowBudgetKg, 0.01);
check("total captured gas", rustPebble?.capturedGasMassKg,
  tsGas?.capturedGasMassKg, 0.1);
compareBodies("individual core mass", rustPebble?.bodies, tsGas?.bodies,
  "coreMassKg", "coreMassKg", 0.1);
compareBodies("individual pebble mass", rustPebble?.bodies, tsGas?.bodies,
  "pebbleAccretedMassKg", "pebbleAccretedMassKg", 0.1);
compareBodies("individual gas envelope mass", rustPebble?.bodies, tsGas?.bodies,
  "envelopeMassKg", "finalEnvelopeMassKg", 0.5);

const rustPlanets = mapById(rust.planets);
const tsPlanets = mapById(ts.planets);
for (const id of [...new Set([...rustPlanets.keys(), ...tsPlanets.keys()])].sort()) {
  const r = rustPlanets.get(id), t = tsPlanets.get(id);
  if (!r || !t) { failures.push("final planet/" + id + ": missing in one engine"); continue; }
  check("semi-major axis/" + id, r.orbital?.semiMajorAxisM, t.orbital?.semiMajorAxisM, 0.05);
  for (const field of ["eccentricity", "inclinationRad"]) {
    const rv = r.orbital?.[field], tv = t.orbital?.[field];
    if (!Number.isFinite(rv) || !Number.isFinite(tv)) {
      failures.push(field + "/" + id + ": missing/non-finite value");
    } else {
      const abs = Math.abs(rv - tv), rel = pct(rv, tv);
      const pass = abs <= 1e-6 || rel <= 0.1;
      results.push({name:field + "/" + id,absoluteError:abs,relativeErrorPct:rel,pass});
      if (!pass) failures.push(field + "/" + id + ": abs=" + abs.toExponential(4) + ", rel=" + rel.toExponential(4) + "% (limits: 1e-6 absolute or 0.1% relative)");
    }
  }
  const ri = r.interior ?? {}, ti = t.interior ?? {};
  for (const [label, rf, tf] of [
    ["central temperature","centralTemperatureK","centralTemperatureK"],
    ["central pressure","centralPressurePa","centralPressurePa"],
    ["bulk density","bulkDensityKgM3","bulkDensityKgM3"]
  ]) check(label + "/" + id, ri[rf], ti[tf], 0.1);
}
const rustSat = mapById(rust.planets?.map(p => ({id:p.id,count:p.satellites?.length ?? 0})));
const tsSat = mapById(ts.stages?.circumplanetarySatelliteSystems?.planets);
for (const id of [...new Set([...rustSat.keys(), ...tsSat.keys()])].sort()) {
  exact("satellite count/" + id, rustSat.get(id)?.count, tsSat.get(id)?.satelliteCount);
}
const passed = results.filter(x => x.pass).length;
console.log("PSFE_PARITY_TOLERANCE_REPORT=" + JSON.stringify({seed:rust.seed,passed,total:results.length,failed:failures.length,results,failures}));
if (failures.length) {
  console.error("PSFE parity is outside the agreed tolerances (" + failures.length + " mismatches).");
  process.exitCode = 1;
} else {
  console.log("All configured PSFE numerical parity tolerances passed.");
}
