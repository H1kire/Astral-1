import { describe,it,expect } from "vitest";
import { AU,DAY,G,PLANETS,DWARF_PLANETS,SATELLITES,SUN_MASS,N_BODY_MAX_STEP_SECONDS,advanceNBodyState,createSolarSystemNBodyState,createFullSolarSystemNBodyState,leapfrogStep,nBodyAccelerations,orbitalPeriodSeconds,orbitalPosition,osculatingOrbitPoints,satelliteOrbitalPosition,satelliteOrbitalNormal,solveKepler,calculateSphereOfInfluence,createSphereOfInfluenceCatalog,findDominantSphereOfInfluence,advanceNBodyAndSpacecraft,spacecraftSafeStepSeconds,PLANETARY_ROTATIONS,planetaryRotationAngle } from "../src/physics";
describe("astronomy catalogue",()=>{
 it("contains eight planets and the copied giant-planet moon catalogue",()=>{expect(PLANETS).toHaveLength(8);expect(SATELLITES.length).toBe(42);for(const parent of ["jupiter","saturn","uranus","neptune"])expect(SATELLITES.filter(m=>m.parentId===parent).length).toBeGreaterThan(4);});
 it("solves Kepler equation",()=>{for(const e of [0,.0167,.2056,.75])for(const M of [0,.2,1.4,3.1,5.9]){const E=solveKepler(M,e),m=((M%(2*Math.PI))+2*Math.PI)%(2*Math.PI);expect(Math.abs(E-e*Math.sin(E)-m)).toBeLessThan(1e-11);}});
 it("keeps Earth near one AU, its orbit in the horizontal XZ plane, and year near 365.256 days",()=>{const earth=PLANETS.find(x=>x.id==="earth")!;const p=orbitalPosition(earth);expect(Math.hypot(p.x,p.y,p.z)/AU).toBeGreaterThan(.98);expect(Math.abs(p.y)/AU).toBeLessThan(1e-5);expect(orbitalPeriodSeconds(earth)/DAY).toBeCloseTo(365.256,0);});
 it("uses JPL Laplace-plane reference frames for regular Jupiter and Saturn moons",()=>{\n  for(const id of ["io","europa","amalthea","thebe","adrastea","metis","mimas","enceladus","tethys","dione","rhea","janus","epimetheus","helene","atlas","prometheus","pandora","pan"])expect(SATELLITES.find(m=>m.id===id)?.orbitalReferenceFrame).toBe("laplace");\n });\n it("provides finite positions and normalized orbital poles for frame-corrected satellites",()=>{for(const b of PLANETS){const p=orbitalPosition(b,DAY,SUN_MASS);expect([p.x,p.y,p.z].every(Number.isFinite)).toBe(true);}for(const b of SATELLITES){const p=satelliteOrbitalPosition(b,DAY),n=satelliteOrbitalNormal(b);expect([p.x,p.y,p.z,...Object.values(n)].every(Number.isFinite)).toBe(true);expect(Math.hypot(n.x,n.y,n.z)).toBeCloseTo(1,10);}});
});

describe("planetary axial rotation",()=>{
 it("provides sidereal rotation data for all planets and Pluto",()=>{
  expect(PLANETARY_ROTATIONS).toHaveLength(9);
  expect(PLANETARY_ROTATIONS.map(rotation=>rotation.bodyId)).toEqual(["mercury","venus","earth","mars","jupiter","saturn","uranus","neptune","pluto"]);
  expect(PLANETARY_ROTATIONS.every(rotation=>rotation.periodSeconds!==0&&Number.isFinite(rotation.axialTiltRad))).toBe(true);
 });
 it("preserves prograde and retrograde spin directions",()=>{
  const earth=PLANETARY_ROTATIONS.find(rotation=>rotation.bodyId==="earth")!;
  const venus=PLANETARY_ROTATIONS.find(rotation=>rotation.bodyId==="venus")!;
  const uranus=PLANETARY_ROTATIONS.find(rotation=>rotation.bodyId==="uranus")!;
  const pluto=PLANETARY_ROTATIONS.find(rotation=>rotation.bodyId==="pluto")!;
  expect(earth.periodSeconds).toBeGreaterThan(0);
  expect(venus.periodSeconds).toBeLessThan(0);
  expect(uranus.periodSeconds).toBeLessThan(0);
  expect(pluto.periodSeconds).toBeLessThan(0);
  expect(planetaryRotationAngle("earth",earth.periodSeconds/4)).toBeCloseTo(Math.PI/2,10);
  expect(planetaryRotationAngle("venus",Math.abs(venus.periodSeconds)/4)).toBeCloseTo(3*Math.PI/2,10);
 });
 it("rejects unknown bodies and non-finite simulation time",()=>{
  expect(()=>planetaryRotationAngle("unknown",1)).toThrow();
  expect(()=>planetaryRotationAngle("earth",Number.NaN)).toThrow();
 });
});

describe("N-body leapfrog core",()=>{
 it("computes mutual Newtonian accelerations",()=>{const a=nBodyAccelerations([1e10,1e10],[{x:0,y:0,z:0},{x:10,y:0,z:0}]);expect(a[0].x).toBeGreaterThan(0);expect(a[1].x).toBeLessThan(0);expect(a[0].x).toBeCloseTo(-a[1].x,12);});
 it("advances a finite two-body state",()=>{const state={masses:[1e20,1e10],positions:[{x:0,y:0,z:0},{x:1000,y:0,z:0}],velocities:[{x:0,y:0,z:0},{x:0,y:80,z:0}]};const next=leapfrogStep(state,1);expect(next.positions[1].y).toBeGreaterThan(0);expect(next.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);});
 it("initializes a barycentric Sun-plus-eight-planets state",()=>{const s=createSolarSystemNBodyState();expect(s.masses).toHaveLength(9);expect(s.positions).toHaveLength(9);expect(s.ids?.[0]).toBe("sun");expect(s.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);});
 it("advances a full Solar System state with bounded leapfrog steps",()=>{const s=advanceNBodyState(createSolarSystemNBodyState(),DAY);expect(s.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);});
 it("initializes the complete barycentric Sun, planets, Pluto, and satellite system",()=>{const s=createFullSolarSystemNBodyState();expect(s.masses).toHaveLength(1+PLANETS.length+DWARF_PLANETS.length+SATELLITES.length);expect(s.ids).toContain("pluto");expect(s.ids).toContain("charon");expect(s.ids).toContain("enceladus");expect(s.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);expect(s.velocities.flatMap(v=>[v.x,v.y,v.z]).every(Number.isFinite)).toBe(true);let x=0,y=0,z=0;for(let i=0;i<s.masses.length;i++){x+=s.positions[i].x*s.masses[i];y+=s.positions[i].y*s.masses[i];z+=s.positions[i].z*s.masses[i];}const total=s.masses.reduce((a,b)=>a+b,0);expect(Math.hypot(x,y,z)/total).toBeLessThan(1e-5);});
 it("integrates every included moon dynamically with a satellite-safe timestep",()=>{const initial=createFullSolarSystemNBodyState(),next=advanceNBodyState(initial,DAY,N_BODY_MAX_STEP_SECONDS);expect(next.positions).toHaveLength(initial.positions.length);expect(next.positions.flatMap(p=>[p.x,p.y,p.z]).every(Number.isFinite)).toBe(true);expect(N_BODY_MAX_STEP_SECONDS).toBe(900);});
 it("rejects singular overlapping bodies",()=>{expect(()=>nBodyAccelerations([1,1],[{x:0,y:0,z:0},{x:0,y:0,z:0}])).toThrow();});
});

describe("sphere of influence and spacecraft navigation",()=>{
 it("calculates separate Laplace SOI and Hill stability radii",()=>{const earth=PLANETS.find(body=>body.id==="earth")!;const soi=calculateSphereOfInfluence(earth,SUN_MASS);expect(soi.soiRadiusM).toBeGreaterThan(900_000_000);expect(soi.hillRadiusM).toBeGreaterThan(1_000_000_000);expect(soi.hillRadiusM).toBeGreaterThan(soi.soiRadiusM);});
 it("creates SOI data for every planet, dwarf planet and catalogued moon",()=>{const catalog=createSphereOfInfluenceCatalog();expect(catalog).toHaveLength(PLANETS.length+DWARF_PLANETS.length+SATELLITES.length);expect(catalog.find(entry=>entry.bodyId==="moon")?.parentId).toBe("earth");expect(catalog.every(entry=>entry.soiRadiusM>0&&entry.hillRadiusM>0)).toBe(true);});
 it("selects the innermost SOI containing a position",()=>{const bodies=createFullSolarSystemNBodyState();const earthIndex=bodies.ids!.indexOf("earth");const earth=bodies.positions[earthIndex];const selected=findDominantSphereOfInfluence({x:earth.x+100_000_000,y:earth.y,z:earth.z},bodies);expect(selected?.bodyId).toBe("earth");expect(findDominantSphereOfInfluence({x:1e20,y:1e20,z:1e20},bodies)).toBeNull();});
 it("reduces the spacecraft timestep near a planet for stable local orbits",()=>{const bodies=createFullSolarSystemNBodyState();const i=bodies.ids!.indexOf("earth");const earth=bodies.positions[i];expect(spacecraftSafeStepSeconds({x:earth.x+7_000_000,y:earth.y,z:earth.z},bodies)).toBeLessThan(60);expect(spacecraftSafeStepSeconds({x:0,y:0,z:0},bodies)).toBeGreaterThan(0);});
 it("integrates a spacecraft as a massless test particle with continuous velocity",()=>{const bodies=createFullSolarSystemNBodyState();const i=bodies.ids!.indexOf("earth");const earth=bodies.positions[i],v=bodies.velocities[i];const craft={position:{x:earth.x+7_000_000,y:earth.y,z:earth.z},velocity:{x:v.x,y:v.y+7_500,z:v.z}};const result=advanceNBodyAndSpacecraft(bodies,craft,60,N_BODY_MAX_STEP_SECONDS);expect(result.spacecraft.position.x).not.toBe(craft.position.x);expect(result.bodies.ids).toEqual(bodies.ids);expect([...Object.values(result.spacecraft.position),...Object.values(result.spacecraft.velocity)].every(Number.isFinite)).toBe(true);});
});
describe("instantaneous osculating orbit geometry",()=>{
 it("draws an ellipse through the body's current position",()=>{
  const mu=G*1e20,r={x:1000,y:0,z:0},v={x:0,y:Math.sqrt(mu/1000),z:0};
  const points=osculatingOrbitPoints(r,v,1e20,0,256);
  expect(points).toHaveLength(257);
  const nearest=Math.min(...points.map(p=>Math.hypot(p.x-r.x,p.y-r.y,p.z-r.z)));
  expect(nearest).toBeLessThan(1e-8);
  expect(points.every(p=>[p.x,p.y,p.z].every(Number.isFinite))).toBe(true);
 });
 it("rejects unbound and degenerate states",()=>{
  expect(()=>osculatingOrbitPoints({x:1000,y:0,z:0},{x:0,y:1e9,z:0},1e20)).toThrow();
  expect(()=>osculatingOrbitPoints({x:0,y:0,z:0},{x:0,y:1,z:0},1e20)).toThrow();
 });
});

describe("eccentric osculating orbit phase",()=>{
 it("starts the sampled ellipse at the current position rather than periapsis",()=>{
  const centralMass=1e20,mu=G*centralMass,a=1000,e=.2,E=.7;
  const n=Math.sqrt(mu/a**3),denominator=1-e*Math.cos(E);
  const position={x:a*(Math.cos(E)-e),y:a*Math.sqrt(1-e*e)*Math.sin(E),z:0};
  const velocity={x:-a*Math.sin(E)*n/denominator,y:a*Math.sqrt(1-e*e)*Math.cos(E)*n/denominator,z:0};
  const points=osculatingOrbitPoints(position,velocity,centralMass,0,256);
  expect(Math.hypot(points[0].x-position.x,points[0].y-position.y,points[0].z-position.z)).toBeLessThan(1e-8);
 });
});
