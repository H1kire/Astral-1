export const G = 6.6743e-11;
export const AU = 149_597_870_700;
export const DAY = 86_400;
export const SUN_MASS = 1.98847e30;
export const SUN_RADIUS = 695_700_000;

export interface OrbitalBody {
  id: string; name: string; parentId: string; massKg: number; radiusM: number;
  color: string; aM: number; e: number; inclinationRad: number; nodeRad: number;
  argumentRad: number; meanAnomalyRad: number; periodSeconds?: number;
}
export interface Vector3 { x: number; y: number; z: number; }
export interface NBodyState { masses: number[]; positions: Vector3[]; velocities: Vector3[]; ids?: string[]; }

const rad = (d: number) => d * Math.PI / 180;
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
