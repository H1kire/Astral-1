import { describe,expect,it } from "vitest";
import { heliocentricVisibility, projectedOrbitRadius, projectedOrbitVisibility, satelliteDetailVisibility, satelliteOrbitFocusVisibility } from "../src/render-visibility";

describe("Cosmo-riders orbit and label visibility",()=>{
  it("fades heliocentric context smoothly between 0.15 and 0.2 AU",()=>{
    expect(heliocentricVisibility(0.15)).toBe(0);
    expect(heliocentricVisibility(0.175)).toBeGreaterThan(0);
    expect(heliocentricVisibility(0.175)).toBeLessThan(1);
    expect(heliocentricVisibility(0.2)).toBe(1);
  });
  it("fades satellite detail over the original 0.004 AU threshold",()=>{
    expect(satelliteDetailVisibility(0.004)).toBe(0);
    expect(satelliteDetailVisibility(0.0044)).toBeGreaterThan(0);
    expect(satelliteDetailVisibility(0.0048)).toBe(1);
  });
  it("calculates projected orbit size in pixels",()=>{
    expect(projectedOrbitRadius(0,1080,1)).toBe(0);
    expect(projectedOrbitRadius(1,1080,70)).toBeGreaterThan(0);
  });
  it("uses hysteresis and a smooth sub-pixel fade",()=>{
    expect(projectedOrbitVisibility(0.01,undefined).visible).toBe(false);
    expect(projectedOrbitVisibility(0.09,false).visible).toBe(true);
    expect(projectedOrbitVisibility(0.03,true).visible).toBe(true);
    expect(projectedOrbitVisibility(0.01,true).visible).toBe(false);
    expect(projectedOrbitVisibility(0.01,true).opacity).toBe(0);
    expect(projectedOrbitVisibility(0.3,true).opacity).toBeGreaterThan(0);
  });
});

describe("focused satellite orbit visibility",()=>{
  it("keeps the focused moon's orbit hidden below the requested distance and shows it at the threshold",()=>{
    expect(satelliteOrbitFocusVisibility(0.0004419)).toBe(0);
    expect(satelliteOrbitFocusVisibility(0.000442)).toBe(1);
    expect(satelliteOrbitFocusVisibility(0.0005)).toBe(1);
  });
});
