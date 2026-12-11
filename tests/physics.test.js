import test from "node:test";
import assert from "node:assert/strict";
import { AU, DAY, G, PLANETS, SUN, orbitalPeriodSeconds, orbitalPosition, solveKepler } from "../src/physics.js";

test("planet catalogue contains the eight major planets", () => {
  assert.equal(PLANETS.length, 8);
  assert.deepEqual(PLANETS.map((body) => body.id), ["mercury","venus","earth","mars","jupiter","saturn","uranus","neptune"]);
});

test("Kepler solver satisfies the elliptic equation", () => {
  for (const e of [0, .0167, .2056, .75]) {
    for (const M of [0, .2, 1.4, 3.1, 5.9]) {
      const E = solveKepler(M, e);
      assert.ok(Math.abs(E - e * Math.sin(E) - ((M % (2*Math.PI) + 2*Math.PI) % (2*Math.PI))) < 1e-11);
    }
  }
});

test("Earth starts close to one astronomical unit from the Sun", () => {
  const earth = PLANETS.find((body) => body.id === "earth");
  const p = orbitalPosition(earth, 0);
  const distance = Math.hypot(...p);
  assert.ok(distance > .98 * AU && distance < 1.02 * AU);
});

test("orbital periods are consistent with Kepler's third law", () => {
  const earth = PLANETS.find((body) => body.id === "earth");
  const expected = 365.256 * DAY;
  assert.ok(Math.abs(orbitalPeriodSeconds(earth) - expected) / expected < .001);
  assert.ok(G > 6.67e-11 && SUN.massKg > 1.98e30);
});

test("positions advance continuously and remain finite", () => {
  for (const body of PLANETS) {
    const a = orbitalPosition(body, 0);
    const b = orbitalPosition(body, DAY);
    assert.equal(a.length, 3);
    assert.ok([...a, ...b].every(Number.isFinite));
    assert.ok(Math.hypot(...a) > 0);
  }
});
