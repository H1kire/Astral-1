export const G = 6.6743e-11;
export const AU = 149_597_870_700;
export const DAY = 86_400;
const rad = (d: number) => d * Math.PI / 180;
export const SUN_MASS = 1.98847e30;
export const SUN_RADIUS = 695_700_000;

export interface SurfacePassport {
  bodyId?: string;
  bodyMassKg?: number;
  bodyRadiusM?: number;
  atmosphereProfile?: {
    atmosphereRegime?: string;
    surfacePressurePa?: number;
    atmosphericMassKg?: number;
    layers?: Array<{ composition?: Array<{ constituent: string; massFraction: number }>; cloudCondensateMassFraction?: number }>;
  } | null;
  structure?: { crust?: { regions?: Array<{ surfaceCoverageFraction?: number; layers?: Array<{ rock?: string; elementalMassFractions?: Array<{ element: string; massFraction: number }> }> }> }; materialComposition?: { layers?: Array<{ layer: string; mineralInventory?: Array<{ mineral: string; massFractionOfSolid: number }>; elementalInventory?: Array<{ element: string; massFractionOfSolid: number }> }> } } | null;
  giantStructure?: unknown;
  caveats?: string[];
}
export interface OrbitalBody {
  id: string; name: string; parentId: string; massKg: number; radiusM: number;
  color: string; aM: number; e: number; inclinationRad: number; nodeRad: number;
  argumentRad: number; meanAnomalyRad: number; periodSeconds?: number;
  /** Static PSFE generation passport; visual-only consumer, never evolves physics. */
  surfacePassport?: SurfacePassport | null;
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
export const N_BODY_MAX_STEP_SECONDS = 900;

export interface Satellite extends OrbitalBody {
  parentId:string; periodSeconds:number; rotationPeriodSeconds:number|null; rotationDirection:1|-1;
  tidalLock:boolean; axialTiltRad:number|null; poleRightAscensionRad:number|null; poleDeclinationRad:number|null;
  orbitalReferenceFrame:"ecliptic"|"parent-equator"|"laplace";
  orbitalPlanePoleRightAscensionRad:number|null; orbitalPlanePoleDeclinationRad:number|null;
  primeMeridianRad:number;
}
function legacyMoon(id:string,name:string,parentId:string,massKg:number,radiusM:number,aKm:number,e:number,periodDays:number,color:string,inc=0,phase=0):Satellite {
  return {id,name,parentId,massKg,radiusM,aM:aKm*1000,e,inclinationRad:rad(inc),nodeRad:0,argumentRad:0,meanAnomalyRad:rad(phase),periodSeconds:periodDays*DAY,color,
    rotationPeriodSeconds:periodDays*DAY,rotationDirection:1,tidalLock:true,axialTiltRad:null,poleRightAscensionRad:null,poleDeclinationRad:null,
    orbitalReferenceFrame:"ecliptic",orbitalPlanePoleRightAscensionRad:null,orbitalPlanePoleDeclinationRad:null,primeMeridianRad:0};
}
const parentMassKg:Record<string,number>={sun:SUN_MASS,mercury:3.3011e23,venus:4.8675e24,earth:5.9722e24,mars:6.4171e23,jupiter:1.8982e27,saturn:5.6834e26,uranus:8.681e25,neptune:1.02413e26,pluto:1.303e22};
function jplSatellite(
  id:string,name:string,parentId:string,gmKm3S2:number,radiusKm:number,aKm:number,e=0,inclinationDeg=0,argumentDeg=0,meanAnomalyDeg=0,nodeDeg=0,tidalLock=true,
  poleRaDeg:number|null=null,poleDecDeg:number|null=null,orbitalFrame:"ecliptic"|"parent-equator"|"laplace"=parentId==="earth"?"ecliptic":parentId==="jupiter"||parentId==="saturn"?"laplace":"parent-equator",
  planePoleRaDeg:number|null=null,planePoleDecDeg:number|null=null,rotationPeriodHours:number|null=null,rotationDirection:1|-1=1,primeMeridianDeg=0,axialTiltDeg:number|null=null
):Satellite {
  const massKg=gmKm3S2*1e9/G,radiusM=radiusKm*1000,aM=aKm*1000;
  const periodSeconds=2*Math.PI*Math.sqrt(aM**3/(G*(parentMassKg[parentId]+massKg)));
  const satelliteColors:Record<string,string>={io:"#d7c36d",europa:"#b9c4c9",ganymede:"#b9a995",callisto:"#776c62",amalthea:"#a77d61",thebe:"#8c786d",adrastea:"#b2a99a",metis:"#9d8a7d",himalia:"#8b8177",mimas:"#b8c0c8",enceladus:"#d9e1e8",tethys:"#bfc3c6",dione:"#b8b8b5",rhea:"#b5b6b8",titan:"#d6a65c",hyperion:"#a18b78",iapetus:"#9a938a",phoebe:"#82796f",janus:"#aaa49c",epimetheus:"#9c958d",helene:"#c4b8a6",atlas:"#b6a38f",prometheus:"#a18f7e",pandora:"#a89d91",pan:"#9b8978",miranda:"#a6a2a0",ariel:"#c0b7aa",umbriel:"#77736e",titania:"#a79c90",oberon:"#8d877f",naiad:"#8e9ca5",thalassa:"#87959d",despina:"#a0a8ad",galatea:"#9aa4aa",larissa:"#9c9993",proteus:"#8b8884",triton:"#b6c5d0",nereid:"#b5a69b"};
  return {id,name,parentId,massKg,radiusM,aM,e,inclinationRad:rad(inclinationDeg),nodeRad:rad(nodeDeg),argumentRad:rad(argumentDeg),meanAnomalyRad:rad(meanAnomalyDeg),periodSeconds,color:satelliteColors[id]??"#aeb4bd",
    rotationPeriodSeconds:rotationPeriodHours===null?(tidalLock?periodSeconds:null):rotationPeriodHours*3600,rotationDirection,tidalLock,
    axialTiltRad:axialTiltDeg===null?null:rad(axialTiltDeg),poleRightAscensionRad:poleRaDeg===null?null:rad(poleRaDeg),poleDeclinationRad:poleDecDeg===null?null:rad(poleDecDeg),
    orbitalReferenceFrame:orbitalFrame,orbitalPlanePoleRightAscensionRad:planePoleRaDeg===null?null:rad(planePoleRaDeg),orbitalPlanePoleDeclinationRad:planePoleDecDeg===null?null:rad(planePoleDecDeg),primeMeridianRad:rad(primeMeridianDeg)};
}
// Gas-giant satellite mean elements are aligned to JPL SSD's 2000-01-01.5 TDB epoch and reference frames.
export const SATELLITES: readonly Satellite[] = Object.freeze([
  legacyMoon("moon","Луна","earth",7.342e22,1737400,384400,.0549,27.3217,"#aeb4bd",5.145,20),
  legacyMoon("phobos","Фобос","mars",1.0659e16,11266,9376,.0151,.31891,"#99918a",1.08,35),
  legacyMoon("deimos","Деймос","mars",1.4762e15,6200,23463,.0002,1.26244,"#b4aaa0",1.79,160),
  jplSatellite("io","Ио","jupiter",5959.91547,1821.49,421800,.004,0,49.1,330.9,0),
  jplSatellite("europa","Европа","jupiter",3202.71210,1560.80,671100,.009,.5,45,345.4,184),
  jplSatellite("ganymede","Ганимед","jupiter",9887.83275,2631.20,1070400,.001,.2,198.3,324.8,58.5,true,null,null,"laplace",268.2,64.6),
  jplSatellite("callisto","Каллисто","jupiter",7179.28340,2410.30,1882700,.007,.3,43.8,87.4,309.1,true,null,null,"laplace",268.7,64.8),
  jplSatellite("amalthea","Амальтея","jupiter",.16456,83.5,181400,.003,.4,180.1,310.6,282.9),
  jplSatellite("thebe","Фива","jupiter",.03015,49.3,221900,.018,1.1,26.6,182.1,340.4),
  jplSatellite("adrastea","Адрастея","jupiter",.00014,8.2,129000,0,0,0,214.5,0),
  jplSatellite("metis","Метида","jupiter",.00250,21.5,128000,0,0,0,166,0),
  jplSatellite("himalia","Гималия","jupiter",.15155,85,11439000,.160,28.4,321.1,78.3,64.2,false,null,null,"ecliptic",null,null,7.7819),
  jplSatellite("mimas","Мимас","saturn",2.50349,198.2,186000,.020,1.6,160.4,275.3,66.2),
  jplSatellite("enceladus","Энцелад","saturn",7.21037,252.1,238400,.005,0,119.5,57,0),
  jplSatellite("tethys","Тефия","saturn",41.21353,531.1,295000,.001,1.1,335.3,0,273),
  jplSatellite("dione","Диона","saturn",73.11607,561.4,377700,.002,0,116,212,0),
  jplSatellite("rhea","Рея","saturn",153.94175,763.5,527200,.001,.3,44.3,31.5,133.7),
  jplSatellite("titan","Титан","saturn",8978.13710,2574.76,1221900,.029,.3,78.3,11.7,78.6,true,null,null,"laplace",36.4,84.0),
  jplSatellite("hyperion","Гиперион","saturn",.37049,135,1481500,.105,.6,214,122.9,87.1,false,null,null,"laplace",40.2,83.6),
  jplSatellite("iapetus","Япет","saturn",120.51511,734.3,3561700,.028,7.6,254.5,74.8,86.5,true,null,null,"laplace",288.7,78.9),
  jplSatellite("phoebe","Феба","saturn",.55479,106.5,12929400,.164,175.2,240.3,308,192.7,false,null,null,"laplace",276,67.5,9.0),
  jplSatellite("janus","Янус","saturn",.12662,89.2,151500,.007,.2,11.1,111.7,159.9),
  jplSatellite("epimetheus","Эпиметей","saturn",.03514,58.2,151400,.020,.3,96.3,197.2,189.8),
  jplSatellite("helene","Елена","saturn",.00048,18,377600,.007,.2,194.3,295.5,260.8),
  jplSatellite("atlas","Атлас","saturn",.00037,15.1,137700,.001,0,82.3,289.1,0),
  jplSatellite("prometheus","Прометей","saturn",.01071,43.1,139400,.002,0,341.9,135.4,0),
  jplSatellite("pandora","Пандора","saturn",.00926,40.6,141700,.004,0,217.9,123.9,0),
  jplSatellite("pan","Пан","saturn",.00028,14,133600,0,0,0,146.6,0),
  jplSatellite("miranda","Миранда","uranus",4.3,235.8,129846,.001,4.4,154.8,73,100.9),
  jplSatellite("ariel","Ариэль","uranus",83.5,578.9,190929,.001,0,9.6,193.5,0),
  jplSatellite("umbriel","Умбриэль","uranus",85.1,584.7,265986,.004,.1,183.4,253,174.8),
  jplSatellite("titania","Титания","uranus",226.9,788.9,436298,.002,.1,184,68.1,29.5),
  jplSatellite("oberon","Оберон","uranus",205.3,761.4,583511,.002,.1,132.2,143.6,76.8),
  jplSatellite("naiad","Наяда","neptune",.00853,29,48300,.001,4.7,144.5,6.1,38.7),
  jplSatellite("thalassa","Таласса","neptune",.02359,40,50100,.001,.2,223.6,3,124.7),
  jplSatellite("despina","Деспина","neptune",.11673,74,52600,.001,0,182.1,354.1,0),
  jplSatellite("galatea","Галатея","neptune",.18990,79,62000,.001,0,113.9,12,0),
  jplSatellite("larissa","Ларисса","neptune",.25484,96,73600,.001,.2,222,215.1,317.4),
  jplSatellite("proteus","Протей","neptune",2.58342,208,117700,.001,.6,357.2,297.4,355.5),
  jplSatellite("triton","Тритон","neptune",1428.49546,1352.60,354800,0,157.3,0,63,177.7),
  jplSatellite("nereid","Нереида","neptune",.206,170,5513900,.751,5.1,296.8,216.6984,319.5,false,null,null,"ecliptic",null,null,11.594),
  legacyMoon("charon","Харон","pluto",1.586e21,606000,19596,.0002,6.3872,"#aaa49c",0,60)
]);

export function solveKepler(meanAnomaly:number,eccentricity:number,tolerance=1e-13):number {
  if(!Number.isFinite(meanAnomaly)||!Number.isFinite(eccentricity)||eccentricity<0||eccentricity>=1) throw new RangeError("Elliptic orbit requires finite M and 0 <= e < 1.");
  const tau=2*Math.PI, M=((meanAnomaly%tau)+tau)%tau;
  let E=eccentricity<.8?M:Math.PI;
  for(let i=0;i<64;i++){const delta=(E-eccentricity*Math.sin(E)-M)/(1-eccentricity*Math.cos(E));E-=delta;if(Math.abs(delta)<=tolerance)return E;}
  throw new Error("Kepler equation did not converge.");
}
const PARENT_POLES:Record<string,{ra:number;dec:number}> = {
  earth:{ra:rad(0),dec:rad(90)},mars:{ra:rad(317.68143),dec:rad(52.88650)},
  jupiter:{ra:rad(268.056595),dec:rad(64.495303)},saturn:{ra:rad(40.589),dec:rad(83.537)},
  uranus:{ra:rad(257.311),dec:rad(-15.175)},neptune:{ra:rad(299.36),dec:rad(43.46)}
};
function satelliteFrameTransform(state:Vector3,body:Satellite):Vector3 {
  if(body.orbitalReferenceFrame==="ecliptic")return state;
  const pole=body.orbitalReferenceFrame==="laplace"
    ? (body.orbitalPlanePoleRightAscensionRad===null||body.orbitalPlanePoleDeclinationRad===null?PARENT_POLES[body.parentId]??null:{ra:body.orbitalPlanePoleRightAscensionRad,dec:body.orbitalPlanePoleDeclinationRad})
    : PARENT_POLES[body.parentId];
  if(!pole)return state;
  const epsilon=rad(23.4392911),ra=pole.ra,dec=pole.dec;
  const n=[Math.cos(dec)*Math.cos(ra),Math.cos(epsilon)*Math.cos(dec)*Math.sin(ra)+Math.sin(epsilon)*Math.sin(dec),-Math.sin(epsilon)*Math.cos(dec)*Math.sin(ra)+Math.cos(epsilon)*Math.sin(dec)];
  const normalize=(v:number[])=>{const m=Math.hypot(...v)||1;return v.map(x=>x/m);};
  const x=normalize([1-n[0]*n[0],-n[1]*n[0],-n[2]*n[0]]);
  const y=normalize([n[1]*x[2]-n[2]*x[1],n[2]*x[0]-n[0]*x[2],n[0]*x[1]-n[1]*x[0]]);
  // Astral-1 stores orbital planes in XZ (Y is north); the source catalogue's
  // reference-frame transform uses XY (Z is north). Swap Y/Z around the transform.
  const local={x:state.x,y:state.z,z:state.y};
  const transformed={x:x[0]*local.x+y[0]*local.y+n[0]*local.z,y:x[1]*local.x+y[1]*local.y+n[1]*local.z,z:x[2]*local.x+y[2]*local.y+n[2]*local.z};
  return {x:transformed.x,y:transformed.z,z:transformed.y};
}
export function satelliteOrbitalNormal(body:Satellite):Vector3 {
  return satelliteFrameTransform({x:0,y:1,z:0},body);
}
export function satelliteOrbitalPosition(body:Satellite,elapsedSeconds=0,parentMass=parentMassKg[body.parentId]):Vector3 {
  return satelliteFrameTransform(orbitalPosition(body,elapsedSeconds,parentMass),body);
}
export function satelliteOrbitalVelocity(body:Satellite,elapsedSeconds=0,parentMass=parentMassKg[body.parentId]):Vector3 {
  return satelliteFrameTransform(orbitalVelocity(body,elapsedSeconds,parentMass),body);
}

/** Builds the instantaneous osculating ellipse from a body's current relative state. */
export function osculatingOrbitPoints(position:Vector3,velocity:Vector3,centralMassKg:number,bodyMassKg=0,samples=256):Vector3[] {
  const values=[position.x,position.y,position.z,velocity.x,velocity.y,velocity.z,centralMassKg,bodyMassKg];
  if(!values.every(Number.isFinite)||centralMassKg<=0||bodyMassKg<0||!Number.isInteger(samples)||samples<16)throw new RangeError("Osculating orbit requires finite state, positive central mass, and at least 16 samples.");
  const r=Math.hypot(position.x,position.y,position.z),v2=velocity.x**2+velocity.y**2+velocity.z**2;
  if(r<=0)throw new RangeError("Osculating orbit position cannot be zero.");
  const mu=G*(centralMassKg+bodyMassKg);
  const h={x:position.y*velocity.z-position.z*velocity.y,y:position.z*velocity.x-position.x*velocity.z,z:position.x*velocity.y-position.y*velocity.x};
  const hLength=Math.hypot(h.x,h.y,h.z);
  if(hLength<=0)throw new RangeError("Osculating orbit requires non-zero angular momentum.");
  const vxh={x:velocity.y*h.z-velocity.z*h.y,y:velocity.z*h.x-velocity.x*h.z,z:velocity.x*h.y-velocity.y*h.x};
  const eVector={x:vxh.x/mu-position.x/r,y:vxh.y/mu-position.y/r,z:vxh.z/mu-position.z/r};
  const eccentricity=Math.hypot(eVector.x,eVector.y,eVector.z);
  const inverseA=2/r-v2/mu;
  if(inverseA<=0||eccentricity>=1)throw new RangeError("Only bound elliptic osculating orbits can be drawn.");
  const semiMajorAxis=1/inverseA;
  const hHat={x:h.x/hLength,y:h.y/hLength,z:h.z/hLength};
  const pHat=eccentricity>1e-10
    ? {x:eVector.x/eccentricity,y:eVector.y/eccentricity,z:eVector.z/eccentricity}
    : {x:position.x/r,y:position.y/r,z:position.z/r};
  const qHat={x:hHat.y*pHat.z-hHat.z*pHat.y,y:hHat.z*pHat.x-hHat.x*pHat.z,z:hHat.x*pHat.y-hHat.y*pHat.x};
  const minorFactor=Math.sqrt(Math.max(0,1-eccentricity*eccentricity));
  const cosE=eccentricity>1e-10?(1-r/semiMajorAxis)/eccentricity:1;
  const sinE=eccentricity>1e-10?(position.x*qHat.x+position.y*qHat.y+position.z*qHat.z)/(semiMajorAxis*minorFactor):0;
  const currentE=Math.atan2(sinE,cosE);
  const points:Vector3[]=[];
  for(let i=0;i<=samples;i++){
    const E=currentE+i/samples*2*Math.PI,c=Math.cos(E),s=Math.sin(E);
    const x=semiMajorAxis*(c-eccentricity),y=semiMajorAxis*minorFactor*s;
    points.push({x:pHat.x*x+qHat.x*y,y:pHat.y*x+qHat.y*y,z:pHat.z*x+qHat.z*y});
  }
  return points;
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
    const relativePosition=satelliteOrbitalPosition(satellite,0,parent.massKg);
    const relativeVelocity=satelliteOrbitalVelocity(satellite,0,parent.massKg);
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
