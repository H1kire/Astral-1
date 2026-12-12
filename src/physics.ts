export const G = 6.6743e-11;
export const AU = 149_597_870_700;
export const DAY = 86_400;
const rad = (d: number) => d * Math.PI / 180;
export const SUN_MASS = 1.98847e30;
export const SUN_RADIUS = 695_700_000;

export interface OrbitalBody {
  id: string; name: string; parentId: string; massKg: number; radiusM: number;
  color: string; aM: number; e: number; inclinationRad: number; nodeRad: number;
  argumentRad: number; meanAnomalyRad: number; periodSeconds?: number;
}
export interface Vector3 { x: number; y: number; z: number; }

/**
 * Sidereal axial rotation data.
 * Periods are signed (negative = retrograde) and sourced from JPL Solar System Dynamics.
 * Tilt is the acute angle of the spin-axis line to the orbital normal; retrograde
 * direction is carried by the signed period, avoiding a duplicated 180-degree flip.
 */
export interface PlanetaryRotation { bodyId:string; periodSeconds:number; axialTiltRad:number; }
export const PLANETARY_ROTATIONS:readonly PlanetaryRotation[]=Object.freeze([
  {bodyId:"mercury",periodSeconds:58.6462*DAY,axialTiltRad:rad(.034)},
  {bodyId:"venus",periodSeconds:-243.018*DAY,axialTiltRad:rad(2.64)},
  {bodyId:"earth",periodSeconds:.99726968*DAY,axialTiltRad:rad(23.439)},
  {bodyId:"mars",periodSeconds:1.02595676*DAY,axialTiltRad:rad(25.19)},
  {bodyId:"jupiter",periodSeconds:.41354*DAY,axialTiltRad:rad(3.13)},
  {bodyId:"saturn",periodSeconds:.44401*DAY,axialTiltRad:rad(26.73)},
  {bodyId:"uranus",periodSeconds:-.71833*DAY,axialTiltRad:rad(82.23)},
  {bodyId:"neptune",periodSeconds:.67125*DAY,axialTiltRad:rad(28.32)},
  {bodyId:"pluto",periodSeconds:-6.3872*DAY,axialTiltRad:rad(60.39)}
]);
const planetaryRotationById=new Map(PLANETARY_ROTATIONS.map(rotation=>[rotation.bodyId,rotation] as const));
/** Returns the signed sidereal spin phase in [0, 2π), independent of orbital motion. */
export function planetaryRotationAngle(bodyId:string,elapsedSeconds:number):number {
  if(!Number.isFinite(elapsedSeconds))throw new RangeError("Planetary rotation time must be finite.");
  const rotation=planetaryRotationById.get(bodyId);
  if(!rotation)throw new RangeError(`No sidereal rotation data for "${bodyId}".`);
  const angle=2*Math.PI*elapsedSeconds/rotation.periodSeconds;
  return ((angle%(2*Math.PI))+2*Math.PI)%(2*Math.PI);
}

export interface NBodyState { masses: number[]; positions: Vector3[]; velocities: Vector3[]; ids?: string[]; }


function planet(id:string,name:string,massKg:number,radiusM:number,aAU:number,e:number,inc:number,L:number,peri:number,node:number,color:string):OrbitalBody {
  return {id,name,parentId:"sun",massKg,radiusM,aM:aAU*AU,e,inclinationRad:rad(inc),nodeRad:rad(node),argumentRad:rad(peri-node),meanAnomalyRad:rad(L-peri),color};
}
export const PLANETS: readonly OrbitalBody[] = Object.freeze([
  planet("mercury","Меркурий",3.3011e23,2439700,.38709927,.20563593,7.00497902,252.25032350,77.45779628,48.33076593,"#92918c"),
  planet("venus","Венера",4.8675e24,6051800,.72333566,.00677672,3.39467605,181.97909950,131.60246718,76.67984255,"#d3a66a"),
  planet("earth","Земля",5.9722e24,6371008.4,1.00000011,.01671022,.00005,100.46435,102.94719,-11.26064,"#4b8de0"),
  planet("mars","Марс",6.4171e23,3389500,1.52371034,.09339410,1.84969142,-4.55343205,-23.94362959,49.55953891,"#c56a4d"),
  planet("jupiter","Юпитер",1.8982e27,69911000,5.202887,.04838624,1.30439695,34.39644051,14.72847983,100.47390909,"#c69b76"),
  planet("saturn","Сатурн",5.6834e26,58232000,9.53667594,.05386179,2.48599187,49.95424423,92.59887831,113.66242448,"#d4bd8b"),
  planet("uranus","Уран",8.681e25,25362000,19.18916464,.04725744,.77263783,313.23810451,170.95427630,74.01692503,"#80c8d0"),
  planet("neptune","Нептун",1.02413e26,24622000,30.06992276,.00859048,1.77004347,304.88003,44.96476227,131.78422574,"#477acb")
]);


export const DWARF_PLANETS: readonly OrbitalBody[] = Object.freeze([
  planet("pluto","Плутон",1.303e22,1_188_300,39.482,.2488,17.14,238.929,224.068,110.299,"#b9a99b")
]);
/** One-hour cap resolves the shortest included major-moon orbit (Enceladus). */
export const N_BODY_MAX_STEP_SECONDS = DAY / 24;

export interface Satellite extends OrbitalBody { parentId:string; periodSeconds:number; }
function moon(id:string,name:string,parentId:string,massKg:number,radiusM:number,aKm:number,e:number,periodDays:number,color:string,inc=0,phase=0):Satellite {
  return {id,name,parentId,massKg,radiusM,aM:aKm*1000,e,inclinationRad:rad(inc),nodeRad:0,argumentRad:0,meanAnomalyRad:rad(phase),periodSeconds:periodDays*DAY,color};
}
export const SATELLITES: readonly Satellite[] = Object.freeze([
  moon("moon","Луна","earth",7.342e22,1737400,384400,.0549,27.3217,"#aeb4bd",5.145,20),
  moon("phobos","Фобос","mars",1.0659e16,11266,9376,.0151,.31891,"#99918a",1.08,35),
  moon("deimos","Деймос","mars",1.4762e15,6200,23463,.0002,1.26244,"#b4aaa0",1.79,160),
  moon("io","Ио","jupiter",8.9319e22,1821600,421700,.0041,1.7691,"#d7c36d",.04,40),
  moon("europa","Европа","jupiter",4.7998e22,1560800,671100,.009,3.5512,"#b9c4c9",.47,130),
  moon("ganymede","Ганимед","jupiter",1.4819e23,2634100,1070400,.0013,7.1546,"#b9a995",.21,210),
  moon("callisto","Каллисто","jupiter",1.0759e23,2410300,1882700,.0074,16.689,"#776c62",.28,290),
  moon("enceladus","Энцелад","saturn",1.0802e20,252100,238000,.0047,1.3702,"#d9e1e8",.02,15),
  moon("rhea","Рея","saturn",2.3065e21,763800,527000,.001,4.5182,"#b5b6b8",.35,120),
  moon("titan","Титан","saturn",1.3452e23,2574730,1221870,.0288,15.945,"#d6a65c",.33,225),
  moon("triton","Тритон","neptune",2.14e22,1353400,354759,.000016,5.8769,"#b6c5d0",156.9,270),
  moon("charon","Харон","pluto",1.586e21,606000,19596,.0002,6.3872,"#aaa49c",0,60)
]);

export function solveKepler(meanAnomaly:number,eccentricity:number,tolerance=1e-13):number {
  if(!Number.isFinite(meanAnomaly)||!Number.isFinite(eccentricity)||eccentricity<0||eccentricity>=1) throw new RangeError("Elliptic orbit requires finite M and 0 <= e < 1.");
  const tau=2*Math.PI, M=((meanAnomaly%tau)+tau)%tau;
  let E=eccentricity<.8?M:Math.PI;
  for(let i=0;i<64;i++){const delta=(E-eccentricity*Math.sin(E)-M)/(1-eccentricity*Math.cos(E));E-=delta;if(Math.abs(delta)<=tolerance)return E;}
  throw new Error("Kepler equation did not converge.");
}
export function orbitalPosition(body:OrbitalBody,elapsedSeconds=0,centralMass=SUN_MASS):Vector3 {
  const mu=G*(centralMass+body.massKg), n=body.periodSeconds?2*Math.PI/body.periodSeconds:Math.sqrt(mu/(body.aM**3));
  const E=solveKepler(body.meanAnomalyRad+n*elapsedSeconds,body.e);
  const x=body.aM*(Math.cos(E)-body.e), y=body.aM*Math.sqrt(1-body.e**2)*Math.sin(E);
  const co=Math.cos(body.nodeRad),so=Math.sin(body.nodeRad),cw=Math.cos(body.argumentRad),sw=Math.sin(body.argumentRad),ci=Math.cos(body.inclinationRad),si=Math.sin(body.inclinationRad);
  const X=(co*cw-so*sw*ci)*x+(-co*sw-so*cw*ci)*y;
  const Y=sw*si*x+cw*si*y;
  const Z=(so*cw+co*sw*ci)*x+(-so*sw+co*cw*ci)*y;
  return {x:X,y:Y,z:Z};
}

export function orbitalVelocity(body:OrbitalBody,elapsedSeconds=0,centralMass=SUN_MASS):Vector3 {
  const mu=G*(centralMass+body.massKg),n=body.periodSeconds?2*Math.PI/body.periodSeconds:Math.sqrt(mu/(body.aM**3));
  const E=solveKepler(body.meanAnomalyRad+n*elapsedSeconds,body.e);
  const dEdt=n/(1-body.e*Math.cos(E));
  const x=-body.aM*Math.sin(E)*dEdt,y=body.aM*Math.sqrt(1-body.e**2)*Math.cos(E)*dEdt;
  const co=Math.cos(body.nodeRad),so=Math.sin(body.nodeRad),cw=Math.cos(body.argumentRad),sw=Math.sin(body.argumentRad),ci=Math.cos(body.inclinationRad),si=Math.sin(body.inclinationRad);
  const X=(co*cw-so*sw*ci)*x+(-co*sw-so*cw*ci)*y;
  const Y=sw*si*x+cw*si*y;
  const Z=(so*cw+co*sw*ci)*x+(-so*sw+co*cw*ci)*y;
  return {x:X,y:Y,z:Z};
}
export function createSolarSystemNBodyState():NBodyState {
  const heliocentricPositions=PLANETS.map(body=>orbitalPosition(body));
  const heliocentricVelocities=PLANETS.map(body=>orbitalVelocity(body));
  let sunPosition={x:0,y:0,z:0},sunVelocity={x:0,y:0,z:0};
  for(let i=0;i<PLANETS.length;i++){
    const ratio=PLANETS[i].massKg/SUN_MASS;
    sunPosition=add(sunPosition,scale(heliocentricPositions[i],-ratio));
    sunVelocity=add(sunVelocity,scale(heliocentricVelocities[i],-ratio));
  }
  return {
    ids:["sun",...PLANETS.map(body=>body.id)],
    masses:[SUN_MASS,...PLANETS.map(body=>body.massKg)],
    positions:[sunPosition,...heliocentricPositions.map(pos=>add(pos,sunPosition))],
    velocities:[sunVelocity,...heliocentricVelocities.map(vel=>add(vel,sunVelocity))]
  };
}
export function advanceNBodyState(initial:NBodyState,elapsedSeconds:number,maxStepSeconds=DAY/4):NBodyState {
  if(!Number.isFinite(elapsedSeconds)||!Number.isFinite(maxStepSeconds)||maxStepSeconds<=0) throw new RangeError("N-body elapsed time and maximum timestep must be finite; max timestep must be positive.");
  let state=initial,remaining=elapsedSeconds,steps=0;
  while(Math.abs(remaining)>1e-8){
    if(++steps>200_000) throw new RangeError("N-body request exceeds the 200,000-step safety limit.");
    const dt=Math.sign(remaining)*Math.min(maxStepSeconds,Math.abs(remaining));
    state=leapfrogStep(state,dt);
    remaining-=dt;
  }
  return state;
}


export function createFullSolarSystemNBodyState():NBodyState {
  const massiveBodies=[...PLANETS,...DWARF_PLANETS];
  const bodyById=new Map<string,OrbitalBody>(massiveBodies.map(body=>[body.id,body]));
  const positionById=new Map<string,Vector3>([["sun",{x:0,y:0,z:0}]]);
  const velocityById=new Map<string,Vector3>([["sun",{x:0,y:0,z:0}]]);
  for(const body of massiveBodies){
    positionById.set(body.id,orbitalPosition(body,0,SUN_MASS));
    velocityById.set(body.id,orbitalVelocity(body,0,SUN_MASS));
  }
  for(const satellite of SATELLITES){
    const parent=bodyById.get(satellite.parentId);
    const parentPosition=positionById.get(satellite.parentId);
    const parentVelocity=velocityById.get(satellite.parentId);
    if(!parent||!parentPosition||!parentVelocity)throw new Error(`Missing N-body parent "${satellite.parentId}" for satellite "${satellite.id}".`);
    const relativePosition=orbitalPosition(satellite,0,parent.massKg);
    const relativeVelocity=orbitalVelocity(satellite,0,parent.massKg);
    positionById.set(satellite.id,add(parentPosition,relativePosition));
    velocityById.set(satellite.id,add(parentVelocity,relativeVelocity));
  }
  const ids=["sun",...massiveBodies.map(body=>body.id),...SATELLITES.map(body=>body.id)];
  const masses=[SUN_MASS,...massiveBodies.map(body=>body.massKg),...SATELLITES.map(body=>body.massKg)];
  const positions=ids.map(id=>positionById.get(id)!);
  const velocities=ids.map(id=>velocityById.get(id)!);
  let totalMass=0,center={x:0,y:0,z:0},momentum={x:0,y:0,z:0};
  for(let i=0;i<masses.length;i++){
    totalMass+=masses[i];
    center=add(center,scale(positions[i],masses[i]));
    momentum=add(momentum,scale(velocities[i],masses[i]));
  }
  center=scale(center,1/totalMass);
  const barycentricVelocity=scale(momentum,1/totalMass);
  return {
    ids,masses,
    positions:positions.map(position=>({x:position.x-center.x,y:position.y-center.y,z:position.z-center.z})),
    velocities:velocities.map(velocity=>({x:velocity.x-barycentricVelocity.x,y:velocity.y-barycentricVelocity.y,z:velocity.z-barycentricVelocity.z}))
  };
}

export function orbitalPeriodSeconds(body:OrbitalBody):number { return body.periodSeconds??2*Math.PI*Math.sqrt(body.aM**3/(G*(SUN_MASS+body.massKg))); }

const add=(a:Vector3,b:Vector3):Vector3=>({x:a.x+b.x,y:a.y+b.y,z:a.z+b.z});
const scale=(a:Vector3,s:number):Vector3=>({x:a.x*s,y:a.y*s,z:a.z*s});
export function nBodyAccelerations(masses:number[],positions:Vector3[]):Vector3[] {
  if(masses.length!==positions.length) throw new RangeError("Mass and position arrays must have equal lengths.");
  if(masses.some(mass=>!Number.isFinite(mass)||mass<=0)||positions.some(position=>![position.x,position.y,position.z].every(Number.isFinite)))throw new RangeError("N-body masses must be positive and all positions finite.");
  const out=positions.map(()=>({x:0,y:0,z:0}));
  for(let i=0;i<masses.length;i++) for(let j=i+1;j<masses.length;j++){
    const dx=positions[j].x-positions[i].x,dy=positions[j].y-positions[i].y,dz=positions[j].z-positions[i].z;
    const r2=dx*dx+dy*dy+dz*dz;
    if(r2===0) throw new RangeError("N-body positions cannot overlap.");
    const invR3=1/(r2*Math.sqrt(r2)),f=G*invR3;
    out[i]=add(out[i],scale({x:dx,y:dy,z:dz},f*masses[j]));
    out[j]=add(out[j],scale({x:dx,y:dy,z:dz},-f*masses[i]));
  }
  return out;
}
export function leapfrogStep(state:NBodyState,dt:number):NBodyState {
  if(!Number.isFinite(dt)||dt===0) throw new RangeError("N-body timestep must be finite and non-zero.");
  const a0=nBodyAccelerations(state.masses,state.positions);
  const halfV=state.velocities.map((v,i)=>add(v,scale(a0[i],dt/2)));
  const positions=state.positions.map((p,i)=>add(p,scale(halfV[i],dt)));
  const a1=nBodyAccelerations(state.masses,positions);
  const velocities=halfV.map((v,i)=>add(v,scale(a1[i],dt/2)));
  return {masses:[...state.masses],positions,velocities,ids:state.ids?[...state.ids]:undefined};
}

/** Laplace sphere of influence for navigation and Hill sphere for long-term stability. */
export interface SphereOfInfluence { bodyId:string; parentId:string; soiRadiusM:number; hillRadiusM:number; semiMajorAxisM:number; eccentricity:number; bodyMassKg:number; parentMassKg:number; }
export interface SpacecraftState { position:Vector3; velocity:Vector3; }
export interface NBodySpacecraftState { bodies:NBodyState; spacecraft:SpacecraftState; }
export function calculateSphereOfInfluence(body:OrbitalBody,parentMassKg:number):SphereOfInfluence {
 if(!Number.isFinite(parentMassKg)||parentMassKg<=0||!Number.isFinite(body.massKg)||body.massKg<=0||!Number.isFinite(body.aM)||body.aM<=0||!Number.isFinite(body.e)||body.e<0||body.e>=1)throw new RangeError('SOI requires positive finite masses, a positive semi-major axis, and 0 <= e < 1.');
 const ratio=body.massKg/parentMassKg;
 return {bodyId:body.id,parentId:body.parentId,bodyMassKg:body.massKg,parentMassKg,semiMajorAxisM:body.aM,eccentricity:body.e,soiRadiusM:body.aM*Math.pow(ratio,.4),hillRadiusM:body.aM*(1-body.e)*Math.cbrt(ratio/3)};
}
export function createSphereOfInfluenceCatalog():SphereOfInfluence[] {
 const planets=[...PLANETS,...DWARF_PLANETS];const masses=new Map<string,number>([['sun',SUN_MASS],...planets.map(body=>[body.id,body.massKg] as [string,number])]);
 return [...planets,...SATELLITES].map(body=>{const parentMass=masses.get(body.parentId);if(parentMass===undefined)throw new Error('Missing SOI parent mass for '+body.id+'.');return calculateSphereOfInfluence(body,parentMass);});
}
export function findDominantSphereOfInfluence(position:Vector3,bodies:NBodyState,catalog:readonly SphereOfInfluence[]=createSphereOfInfluenceCatalog()):SphereOfInfluence|null {
 if(![position.x,position.y,position.z].every(Number.isFinite))throw new RangeError('SOI query position must be finite.');if(!bodies.ids||bodies.ids.length!==bodies.positions.length)throw new RangeError('SOI lookup requires body IDs and positions.');
 const indices=new Map(bodies.ids.map((id,index)=>[id,index] as const));let selected:SphereOfInfluence|null=null;
 for(const sphere of catalog){const index=indices.get(sphere.bodyId);if(index===undefined)continue;const center=bodies.positions[index];const dx=position.x-center.x,dy=position.y-center.y,dz=position.z-center.z;if(dx*dx+dy*dy+dz*dz<=sphere.soiRadiusM*sphere.soiRadiusM&&(!selected||sphere.soiRadiusM<selected.soiRadiusM))selected=sphere;}
 return selected;
}
export const SPACECRAFT_ORBIT_RESOLUTION=40;
export function spacecraftSafeStepSeconds(position:Vector3,bodies:NBodyState,maxStepSeconds=N_BODY_MAX_STEP_SECONDS):number {
 if(!Number.isFinite(maxStepSeconds)||maxStepSeconds<=0)throw new RangeError('Maximum spacecraft timestep must be positive and finite.');
 let safeStep=maxStepSeconds;
 for(let i=0;i<bodies.masses.length;i++){const dx=bodies.positions[i].x-position.x,dy=bodies.positions[i].y-position.y,dz=bodies.positions[i].z-position.z;const r2=dx*dx+dy*dy+dz*dz;if(r2===0)throw new RangeError('Spacecraft cannot occupy the exact position of a massive body.');const dynamicalTime=Math.sqrt(r2*Math.sqrt(r2)/(G*bodies.masses[i]));safeStep=Math.min(safeStep,dynamicalTime/SPACECRAFT_ORBIT_RESOLUTION);}
 return safeStep;
}
function testParticleAcceleration(position:Vector3,bodies:NBodyState):Vector3 {
 let acceleration={x:0,y:0,z:0};for(let i=0;i<bodies.masses.length;i++){const dx=bodies.positions[i].x-position.x,dy=bodies.positions[i].y-position.y,dz=bodies.positions[i].z-position.z;const r2=dx*dx+dy*dy+dz*dz;if(r2===0)throw new RangeError('Spacecraft cannot occupy the exact position of a massive body.');const factor=G*bodies.masses[i]/(r2*Math.sqrt(r2));acceleration=add(acceleration,scale({x:dx,y:dy,z:dz},factor));}return acceleration;
}
/** Integrates a massless spacecraft alongside the full N-body system; SOI crossings never change velocity or gravity. */
export function advanceNBodyAndSpacecraft(initialBodies:NBodyState,initialSpacecraft:SpacecraftState,elapsedSeconds:number,maxStepSeconds=N_BODY_MAX_STEP_SECONDS):NBodySpacecraftState {
 if(![initialSpacecraft.position.x,initialSpacecraft.position.y,initialSpacecraft.position.z,initialSpacecraft.velocity.x,initialSpacecraft.velocity.y,initialSpacecraft.velocity.z].every(Number.isFinite))throw new RangeError('Spacecraft position and velocity must be finite.');
 if(!Number.isFinite(elapsedSeconds)||!Number.isFinite(maxStepSeconds)||maxStepSeconds<=0)throw new RangeError('Spacecraft elapsed time and maximum timestep must be finite; max timestep must be positive.');
 let bodies=initialBodies,spacecraft:SpacecraftState={position:{...initialSpacecraft.position},velocity:{...initialSpacecraft.velocity}},remaining=elapsedSeconds,steps=0;
 while(Math.abs(remaining)>1e-8){if(++steps>200000)throw new RangeError('Spacecraft integration exceeds the 200,000-step safety limit.');const safeStep=spacecraftSafeStepSeconds(spacecraft.position,bodies,maxStepSeconds);const dt=Math.sign(remaining)*Math.min(safeStep,Math.abs(remaining));const a0=nBodyAccelerations(bodies.masses,bodies.positions),craftA0=testParticleAcceleration(spacecraft.position,bodies);const halfV=bodies.velocities.map((v,i)=>add(v,scale(a0[i],dt/2))),halfCraftV=add(spacecraft.velocity,scale(craftA0,dt/2));const nextPositions=bodies.positions.map((pos,i)=>add(pos,scale(halfV[i],dt))),nextCraftPosition=add(spacecraft.position,scale(halfCraftV,dt));const nextBodies:NBodyState={...bodies,positions:nextPositions,velocities:halfV};const a1=nBodyAccelerations(nextBodies.masses,nextBodies.positions),craftA1=testParticleAcceleration(nextCraftPosition,nextBodies);bodies={...nextBodies,velocities:halfV.map((v,i)=>add(v,scale(a1[i],dt/2)))};spacecraft={position:nextCraftPosition,velocity:add(halfCraftV,scale(craftA1,dt/2))};remaining-=dt;}
 return {bodies,spacecraft};
}
