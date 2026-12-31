import { describe, expect, it } from "vitest";
import { isSurfaceViewEligible, type SurfaceViewMetrics } from "./surface-streaming-policy";

const eligible: SurfaceViewMetrics = {
  distanceM: 9,
  soiRadiusM: 10,
  alignment: 0.9,
  projectedRadius: 120,
  minimumProjectedRadius: 96,
  onScreen: true
};

describe("surface streaming visibility policy", () => {
  it("accepts a visible body inside its own Laplace sphere", () => {
    expect(isSurfaceViewEligible(eligible)).toBe(true);
  });

  it("uses the same visibility rules when canceling with SOI hysteresis", () => {
    expect(isSurfaceViewEligible({ ...eligible, distanceM: 10.1 }, 1.02)).toBe(true);
    expect(isSurfaceViewEligible({ ...eligible, distanceM: 10.3 }, 1.02)).toBe(false);
  });

  it.each([
    ["behind the camera", { alignment: 0 }],
    ["too small on screen", { projectedRadius: 95.9 }],
    ["outside the viewport", { onScreen: false }],
    ["outside the Laplace sphere", { distanceM: 10.01 }]
  ])("rejects a body that is %s", (_reason, change) => {
    expect(isSurfaceViewEligible({ ...eligible, ...change })).toBe(false);
  });

  it("rejects invalid projection metrics instead of admitting a stream", () => {
    expect(isSurfaceViewEligible({ ...eligible, projectedRadius: Number.NaN })).toBe(false);
  });
});
