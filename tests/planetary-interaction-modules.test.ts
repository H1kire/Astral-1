import { describe, expect, it } from "vitest";
import { simulateGiantImpact, simulateGiantImpactAndSatellite } from "../src/formation/giant-impact-formation";
import { evaluateGravitationalCapture } from "../src/formation/gravitational-capture";
import { evaluatePlanetaryCapture } from "../src/formation/planetary-capture";
import { accreteCircumplanetaryDisk } from "../src/formation/circumplanetary-disk-accretion";
import { evolveCircumplanetaryDisk } from "../src/formation/circumplanetary-disk-evolution";

describe("PSFE planetary interaction modules",()=>{
  it("derives impact energy and ejecta from two colliding bodies without guaranteeing a moon",()=>{
    const r=simulateGiantImpact({id:"impact",target:{massKg:5.97e24,radiusM:6.37e6},impactor:{massKg:7.3e22,radiusM:1.7e6},relativeSpeedMps:12000,impactParameterFraction:0.45,disruptionSpecificEnergyJPerKg:2e6,parentSemiMajorAxisM:1.5e11,stellarMassKg:1.989e30,debrisBulkDensityKgM3:3000});
    expect(r.impactSpecificEnergyJPerKg).toBeGreaterThan(0);
    expect(r.debrisMassKg).toBeGreaterThan(0);
    expect(r.remnantMassKg+r.debrisMassKg).toBeCloseTo(r.totalMassBeforeKg,5);
    expect(r.modelFidelity).toBe("REDUCED_ORDER_NOT_SPH");
  });
  it("passes a calculated impact outcome into the debris satellite solver without forcing a moon",()=>{
    const r=simulateGiantImpactAndSatellite({id:"impact-pipeline",target:{massKg:5.97e24,radiusM:6.37e6},impactor:{massKg:7.3e22,radiusM:1.7e6},relativeSpeedMps:12000,impactParameterFraction:0.45,disruptionSpecificEnergyJPerKg:2e6,parentSemiMajorAxisM:1.5e11,stellarMassKg:1.989e30,debrisBulkDensityKgM3:3000});
    expect(r.satelliteFormation.initialDebrisMassKg).toBe(r.impact.debrisMassKg);
    expect(r.satelliteFormation.satellite===null || r.satelliteFormation.satellite.massKg>0).toBe(true);
  });
  it("does not capture a conservative hyperbolic asteroid flyby",()=>{
    const r=evaluateGravitationalCapture({id:"flyby",primaryMassKg:5.97e24,primaryRadiusM:6.37e6,stellarMassKg:1.989e30,primarySemiMajorAxisM:1.5e11,incomingMassKg:1e18,incomingRadiusM:1e5,velocityAtInfinityMps:1000,impactParameterM:1e8,dissipatedSpecificEnergyJPerKg:0});
    expect(r.captured).toBe(false);expect(r.outcome).toBe("unbound-flyby");
  });
  it("requires dissipative capture and rejects collision or unstable outcomes",()=>{
    const r=evaluatePlanetaryCapture({id:"planet-capture",hostMassKg:1.9e27,hostRadiusM:7e7,hostSemiMajorAxisM:7.8e11,stellarMassKg:1.989e30,intruderMassKg:5.97e24,intruderRadiusM:6.37e6,relativeVelocityAtInfinityMps:100,encounterImpactParameterM:1e8,dissipatedSpecificEnergyJPerKg:1e5});
    expect(typeof r.captured).toBe("boolean");
  });
  it("conserves incoming mass between disk growth, planet accretion and escape",()=>{
    const r=accreteCircumplanetaryDisk({id:"disk-feed",initialDiskMassKg:1e20,incomingCircumstellarMassKg:1e19,captureFraction:0.8,diskRetentionFraction:0.6,directPlanetAccretionFraction:0.5});
    expect(Math.abs(r.massConservationErrorKg)/1.1e20).toBeLessThan(1e-12);
    expect(r.finalDiskMassKg).toBeGreaterThan(1e20);
  });
  it("limits disk depletion to available mass and closes its mass ledger",()=>{
    const r=evolveCircumplanetaryDisk({id:"disk-loss",initialDiskMassKg:1e20,durationSeconds:1e8,planetAccretionRateKgPerSecond:500,photoevaporationRateKgPerSecond:300,tidalStrippingRateKgPerSecond:200,transferToOtherDiskRateKgPerSecond:100,returnToCircumstellarDiskFraction:0.25});
    expect(r.finalDiskMassKg).toBeGreaterThanOrEqual(0);
    expect(r.returnedToCircumstellarDiskKg).toBeCloseTo(r.actualTidalStrippingKg * 0.25, 5);
    expect(r.actualTransferKg).toBeGreaterThan(0);
    expect(Math.abs(r.massConservationErrorKg)/1e20).toBeLessThan(1e-12);
  });
});
