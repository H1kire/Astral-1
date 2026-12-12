import { describe,it,expect } from "vitest";
import { AU,DAY,G,PLANETS,SATELLITES,SUN_MASS,advanceNBodyState,createSolarSystemNBodyState,leapfrogStep,nBodyAccelerations,orbitalPeriodSeconds,orbitalPosition,solveKepler } from "../src/physics";
describe("astronomy catalogue",()=>{
 it("contains eight planets and selected major satellites",()=>{expect(PLANETS).toHaveLength(8);expect(SATELLITES.length).toBeGreaterThanOrEqual(10);});
 it("solves Kepler equation",()=>{for(const e of [0,.0167,.2056,.75])for(const M of [0,.2,1.4,3.1,5.9]){const E=solveKepler(M,e),m=((M%(2*Math.PI))+2*Math.PI)%(2*Math.PI);expect(Math.abs(E-e*Math.sin(E)-m)).toBeLessThan(1e-11);}});
 it("keeps Earth near one AU, its orbit in the horizontal XZ plane, and year near 365.256 days",()=>{const earth=PLANETS.find(x=>x.id==="earth")!;const p=orbitalPosition(earth);expect(Math.hypot(p.x,p.y,p.z)/AU).toBeGreaterThan(.98);expect(Math.abs(p.y)/AU).toBeLessThan(1e-5);expect(orbitalPeriodSeconds(earth)/DAY).toBeCloseTo(365.256,0);});
 it("provides finite positions for planets and satellites",()=>{for(const b of [...PLANETS,...SATELLITES]){const p=orbitalPosition(b,DAY,b.parentId==="sun"?SUN_MASS:5.9722e24);expect([p.x,p.y,p.z].every(Number.isFinite)).toBe(true);}});
});
describe("N-body leapfrog core",()=>{
 it("computes mutual Newtonian accelerations",()=>{const a=nBodyAccelerations([1e10,1e10],[{x:0,y:0,z:0},{x:10,y:0,z:0}]);expect(a[0].x).toBeGreaterThan(0);expect(a[1].x).toBeLessThan(0);expect(a[0].x).toBeCloseTo(-a[1].x,12);});
 it("advances a finite two-body state",()=>{const state={masses:[1e20,1e10],positions:[{x:0,y:0,z:0},{x:1000,y:0,z:0}],velocities:[{x:0,y:0,z:0},{x:0,y:80,z:0}]};const next=leapfrogStep(state,1);expect(next.positions[1].y).toBeGreaterThan(0);expect(next.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);});
 it("initializes a barycentric Sun-plus-eight-planets state",()=>{const s=createSolarSystemNBodyState();expect(s.masses).toHaveLength(9);expect(s.positions).toHaveLength(9);expect(s.ids?.[0]).toBe("sun");expect(s.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);});
 it("advances a full Solar System state with bounded leapfrog steps",()=>{const s=advanceNBodyState(createSolarSystemNBodyState(),DAY);expect(s.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);});
 it("rejects singular overlapping bodies",()=>{expect(()=>nBodyAccelerations([1,1],[{x:0,y:0,z:0},{x:0,y:0,z:0}])).toThrow();});
});
