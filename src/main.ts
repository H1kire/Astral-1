import "../styles.css";
import * as THREE from "three";
import { NearestStarGlare } from "./astr/effects/nearest-star-glare";
import { createBodyLabel, createOrbitLine } from "./astr/scene/visual-primitives";
import { createPlanetAtmosphere, hasAtmosphere, updatePlanetAtmosphere } from "./astr/scene/planetary-atmosphere";
import { STELLAR_AMBIENT_INTENSITY, STELLAR_DIRECT_INTENSITY, STELLAR_HEMISPHERE_INTENSITY } from "./astr/scene/stellar-lighting";
import { downgradePlanetTexture, encodeRasterizedKtx2Surface, generatePlanetTexture, rasterizeKtx2PlanetSurface, restorePlanetTexture, surfaceBumpScale } from "./astr/texture-generator";
import { Ktx2PlanetSurfaceRenderer } from "./astr/texture-generator/surface-ktx2-renderer";
import { CompressedSurfaceCache } from "./astr/texture-generator/surface-cache";
import { isSurfaceViewEligible } from "./astr/texture-generator/surface-streaming-policy";
import { rankSurfaceCandidates, SurfaceStreamingTaskController } from "./astr/texture-generator/surface-streaming-scheduler";
import { estimateSurfaceGpuBytes, SurfaceGpuBudget } from "./astr/texture-generator/surface-gpu-budget";
import { loadAstralGameState, saveAstralGameState } from "./astr/game-state";
import { prepareStarSystemSurfaces } from "./astr/texture-generator/star-system-preparation";
import { initializeAstrLodWasm, PlanetLodManager } from "./astr/lod";
import { WebGPURenderer } from "three/webgpu";
import { CSS2DObject, CSS2DRenderer } from "three/addons/renderers/CSS2DRenderer.js";
import { AU, DAY, PLANETS, DWARF_PLANETS, SATELLITES, SUN_MASS, SUN_RADIUS, N_BODY_MAX_STEP_SECONDS, advanceNBodyState, createFullSolarSystemNBodyState, createSphereOfInfluenceCatalog, orbitalPosition, satelliteOrbitalPosition, satelliteOrbitalNormal, PLANETARY_ROTATIONS, planetaryRotationAngle, osculatingOrbitPoints, type OrbitalBody, type Satellite } from "./physics";
import { heliocentricVisibility, projectedOrbitRadius, projectedOrbitVisibility, satelliteDetailVisibility, satelliteOrbitFocusVisibility } from "./render-visibility";

const STAR_SYSTEM_ID="sol";
const surfaceCacheKey=(bodyId:string)=>STAR_SYSTEM_ID+":"+bodyId;
const host=document.querySelector<HTMLElement>("#scene-area")!;
const status=document.querySelector<HTMLElement>("#scene-status")!;
const textureUpgradeStatus=document.createElement("span");
textureUpgradeStatus.className="texture-upgrade-status";
textureUpgradeStatus.textContent="SURFACE: WAITING";
const localSaveStatus=document.createElement("span");
localSaveStatus.className="local-save-status";
localSaveStatus.textContent="LOCAL SAVE · READY";
const focusAssetStatus=document.createElement("span");
focusAssetStatus.className="focus-asset-status";
focusAssetStatus.textContent="FOCUS: NONE · NO BODY SELECTED";
const firstRenderedSurfaceIds=new Set<string>();
let lastFocusAssetStatusUpdate=0;
const startScreen=document.querySelector<HTMLElement>("#start-screen")!;
const enterGameButton=document.querySelector<HTMLButtonElement>("#enter-game")!;
const startProgress=document.querySelector<HTMLElement>("#start-progress")!;
const clock=document.querySelector<HTMLElement>("#clock")!;
const speedSelect=document.querySelector<HTMLSelectElement>("#time-scale")!;
const menuWindow=document.querySelector<HTMLElement>("#menu-window")!;
const navWindow=document.querySelector<HTMLElement>("#nav-window")!;
const menuOpen=document.querySelector<HTMLButtonElement>("#menu-open")!;
const navOpen=document.querySelector<HTMLButtonElement>("#nav-open")!;
const navClose=document.querySelector<HTMLButtonElement>("#nav-close")!;
const dragHandle=document.querySelector<HTMLElement>("#nav-drag-handle")!;
const menuContent=document.querySelector<HTMLElement>("#nav-content")!;

const scene=new THREE.Scene();
scene.background=new THREE.Color(0x000000);
const camera=new THREE.PerspectiveCamera(60,1,1e-10,160);
const renderer=new WebGPURenderer({antialias:true,alpha:false});
renderer.toneMapping=THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure=0.78;
renderer.outputColorSpace=THREE.SRGBColorSpace;
// Solar-system AU scale makes a single global point-light shadow map too coarse
// to resolve planetary surfaces (the map spans tens of AU while planets are tiny).
// Keep direct sunlight and material shading, but do not self-shadow every planet.
renderer.shadowMap.enabled=false;
const renderPixelRatio=Math.min(window.devicePixelRatio||1,2);
renderer.setPixelRatio(renderPixelRatio);
function getSafeRenderSize():{width:number;height:number} {
  const rect=host.getBoundingClientRect();
  // Fixed viewport bounds prevent a stale/incorrect layout height from becoming a giant GPU texture.
  const viewportWidth=Math.max(1,window.innerWidth-rect.left);
  const viewportHeight=Math.max(1,window.innerHeight-rect.top);
  const maxLogicalDimension=Math.floor(8192/renderPixelRatio);
  return {
    width:Math.max(1,Math.min(Math.floor(rect.width||viewportWidth),Math.floor(viewportWidth),maxLogicalDimension)),
    height:Math.max(1,Math.min(Math.floor(rect.height||viewportHeight),Math.floor(viewportHeight),maxLogicalDimension))
  };
}
const initialRenderSize=getSafeRenderSize();
renderer.setSize(initialRenderSize.width,initialRenderSize.height,false);
renderer.domElement.style.backgroundColor="#000000";
renderer.domElement.id="solar-scene";
renderer.domElement.setAttribute("aria-label","Трёхмерная сцена Солнечной системы");
host.querySelector("#solar-scene")?.remove();
host.prepend(renderer.domElement);
const labels=new CSS2DRenderer();
labels.setSize(initialRenderSize.width,initialRenderSize.height);
labels.domElement.className="label-layer";
host.append(labels.domElement);
// Solar-system distances are measured in AU, not metres. Physical inverse-square
// attenuation with a small candela value makes distant planets effectively black.
// Use a stable game-lighting profile: a bright star point light without distance
// falloff, plus hemisphere and ambient fill so every surface remains readable.
const ambient=new THREE.HemisphereLight(0x526b88,0x17131a,STELLAR_HEMISPHERE_INTENSITY);scene.add(ambient);
const ambientFill=new THREE.AmbientLight(0x596273,STELLAR_AMBIENT_INTENSITY);scene.add(ambientFill);
const sunLight=new THREE.PointLight(0xfff2df,STELLAR_DIRECT_INTENSITY,0,0);
// Global AU-scale shadows cannot resolve planetary radii; local shadow maps can be added later.
sunLight.castShadow=false;
scene.add(sunLight);
const sunMesh=new THREE.Mesh(new THREE.SphereGeometry(SUN_RADIUS/AU,48,32),new THREE.MeshBasicMaterial({color:0xffd18a,toneMapped:false}));
sunMesh.frustumCulled=false;
scene.add(sunMesh);
const nearestStarGlare=new NearestStarGlare();scene.add(nearestStarGlare.sprite);

interface VisualBody { data:OrbitalBody; mesh:THREE.Mesh; orbit:THREE.Line; label:CSS2DObject; rotationAxis:THREE.Quaternion; }
interface VisualSatellite { data:Satellite; mesh:THREE.Mesh; orbit:THREE.Line; label:CSS2DObject; rotationAxis:THREE.Quaternion; }
const planetVisuals=new Map<string,VisualBody>();
const satelliteVisuals=new Map<string,VisualSatellite>();
const allPlanets=[...PLANETS,...DWARF_PLANETS];
const parentById=new Map<string,OrbitalBody>(allPlanets.map(p=>[p.id,p]));
const lodBodyEntries:Array<{body:OrbitalBody;mesh:THREE.Mesh;family:ReturnType<typeof generatePlanetTexture>["family"]}>=[];
const bodyRadius=(b:OrbitalBody)=>b.radiusM/AU;
const sceneQuery=new URLSearchParams(window.location.search);
// Keep the proven procedural sphere active by default until streamed LOD has passed visual validation.
// Opt in to the streamed cube-sphere with ?lod=on; ?lodOff=1 remains a hard override.
const lodEnabled=sceneQuery.get("lod")==="on"&&sceneQuery.get("lodOff")!=="1";
const unlitSurfaceDebug=sceneQuery.get("surface")==="unlit";
const lodDebugEnabled=sceneQuery.get("lodDebug")==="1";
function addPlanetRings(bodyId:string,planetMesh:THREE.Mesh):void {
  // Radii are approximate multiples of each planet's equatorial radius.
  // Each band is a separate annulus so the major gaps and faint outer rings remain visible.
  const profiles:Record<string,{inner:number;outer:number;color:number;opacity:number}[]> = {
    jupiter:[
      {inner:1.23,outer:1.72,color:0x9f927f,opacity:.055},
      {inner:1.72,outer:1.82,color:0xc0ad91,opacity:.20},
      {inner:1.82,outer:3.10,color:0x9f927f,opacity:.035}
    ],
    saturn:[
      {inner:1.24,outer:1.52,color:0x9d8e75,opacity:.34},
      {inner:1.52,outer:1.95,color:0xd2c3a3,opacity:.86},
      {inner:2.02,outer:2.27,color:0xcbbd9d,opacity:.72},
      {inner:2.29,outer:2.34,color:0xb6a88f,opacity:.35}
    ],
    uranus:[
      {inner:1.55,outer:2.02,color:0x87969b,opacity:.30},
      {inner:2.02,outer:3.85,color:0x87969b,opacity:.035}
    ],
    neptune:[
      {inner:1.70,outer:2.56,color:0x596b83,opacity:.22}
    ]
  };
  const bands=profiles[bodyId];if(!bands)return;
  for(let i=0;i<bands.length;i++){
    const band=bands[i];
    const ring=new THREE.Mesh(
      new THREE.RingGeometry(band.inner,band.outer,96),
      new THREE.MeshBasicMaterial({color:band.color,side:THREE.DoubleSide,transparent:true,opacity:band.opacity,depthWrite:false,toneMapped:false})
    );
    // The ring is a child of the planet mesh, so its radii must be local
    // multiples of the planet radius. The parent mesh applies the physical scale.
    ring.userData.ringLod={innerRadius:band.inner,outerRadius:band.outer,baseGeometry:ring.geometry,highGeometry:null as THREE.BufferGeometry|null};
    // RingGeometry lies in XY; rotate it into the planet's equatorial XZ plane.
    // It is a child of the tilted planet, so the complete ring plane follows the true spin axis.
    ring.rotation.x=-Math.PI/2;
    ring.castShadow=true;ring.receiveShadow=true;ring.renderOrder=2+i;
    planetMesh.add(ring);
  }
}

function makeOrbit(body:OrbitalBody):THREE.Line {
  return createOrbitLine(body.parentId==="sun"?0x536984:0x8293a7);
}
function refreshOrbit(line:THREE.Line,bodyId:string,parentId:string):void {
  const bodyIndex=nBodyIndex.get(bodyId),parentIndex=nBodyIndex.get(parentId);
  if(bodyIndex===undefined||parentIndex===undefined)return;
  const bodyPosition=nBodyState.positions[bodyIndex],parentPosition=nBodyState.positions[parentIndex];
  const bodyVelocity=nBodyState.velocities[bodyIndex],parentVelocity=nBodyState.velocities[parentIndex];
  const relativePosition={x:bodyPosition.x-parentPosition.x,y:bodyPosition.y-parentPosition.y,z:bodyPosition.z-parentPosition.z};
  const relativeVelocity={x:bodyVelocity.x-parentVelocity.x,y:bodyVelocity.y-parentVelocity.y,z:bodyVelocity.z-parentVelocity.z};
  let points:ReturnType<typeof osculatingOrbitPoints>;
  try {
    points=osculatingOrbitPoints(relativePosition,relativeVelocity,nBodyState.masses[parentIndex],nBodyState.masses[bodyIndex],256);
  } catch {
    line.userData.orbitValid=false;
    line.visible=false;
    return;
  }
  const attribute=line.geometry.getAttribute("position") as THREE.BufferAttribute;
  for(let i=0;i<points.length;i++)attribute.setXYZ(i,points[i].x/AU,points[i].y/AU,points[i].z/AU);
  attribute.needsUpdate=true;
  line.geometry.computeBoundingSphere();
  line.userData.orbitValid=true;
}
async function initializeSceneAssets():Promise<void> {
for(const body of allPlanets){
  const radius=bodyRadius(body);
  const rotation=PLANETARY_ROTATIONS.find(entry=>entry.bodyId===body.id);
  if(!rotation)throw new Error(`Missing sidereal rotation data for ${body.id}.`);
  const generated=generatePlanetTexture(body,{textureSize:256,seed:STAR_SYSTEM_ID+":"+body.id});const mesh:THREE.Mesh=generated.mesh;
  if(unlitSurfaceDebug){
    const source=generated.mesh.material;
    mesh.material=new THREE.MeshBasicMaterial({map:source.map,color:0xffffff,toneMapped:false});
    source.dispose();
  }
  lodBodyEntries.push({body,mesh,family:generated.family});
  mesh.scale.setScalar(radius);
  const rotationAxis=new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0,0,1),rotation.axialTiltRad);
  const orbit=makeOrbit(body);
  const label=createBodyLabel(body.name);
  label.position.set(0,radius*1.8,0);mesh.add(label);
  addPlanetRings(body.id,mesh);
  mesh.castShadow=true;mesh.receiveShadow=true;
  scene.add(orbit,mesh);planetVisuals.set(body.id,{data:body,mesh,orbit,label,rotationAxis});
  await new Promise<void>(resolve=>requestAnimationFrame(()=>resolve()));
}
for(const moon of SATELLITES){
  const moonRadius=bodyRadius(moon);
  const generated=generatePlanetTexture(moon,{textureSize:256,seed:STAR_SYSTEM_ID+":"+moon.id});const mesh:THREE.Mesh=generated.mesh;
  if(unlitSurfaceDebug){
    const source=generated.mesh.material;
    mesh.material=new THREE.MeshBasicMaterial({map:source.map,color:0xffffff,toneMapped:false});
    source.dispose();
  }
  lodBodyEntries.push({body:moon,mesh,family:generated.family});
  mesh.scale.setScalar(moonRadius);
  const orbit=makeOrbit(moon);
  const label=createBodyLabel(moon.name,"label-moon");
  label.position.set(0,bodyRadius(moon)*2.2,0);mesh.add(label);
  const orbitNormal=moon.tidalLock?satelliteOrbitalNormal(moon):{x:0,y:1,z:0};
  const rotationAxis=new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0,1,0),new THREE.Vector3(orbitNormal.x,orbitNormal.y,orbitNormal.z).normalize());
  mesh.castShadow=true;mesh.receiveShadow=true;
  scene.add(orbit,mesh);satelliteVisuals.set(moon.id,{data:moon,mesh,orbit,label,rotationAxis});
  await new Promise<void>(resolve=>requestAnimationFrame(()=>resolve()));
}
}


// Match Cosmo-riders' familiar system-map camera framing.
const defaultYaw=.72,defaultPitch=1.28,defaultDistance=38;
let yaw=defaultYaw,pitch=defaultPitch,distance=defaultDistance;
const target=new THREE.Vector3(0,0,0),origin=new THREE.Vector3(0,0,0);
let focusId:string|null=null;
let drag:{x:number;y:number;button:number;pointerId:number;moved:boolean}|null=null;
speedSelect.value="1";
let simulatedSeconds=0,timeScale=1,lastFrame=performance.now();
let nBodyState=createFullSolarSystemNBodyState();
const nBodyIndex=new Map(nBodyState.ids!.map((id,index)=>[id,index] as const));
let orbitsVisible=true,labelsVisible=true;
const soiCatalog=createSphereOfInfluenceCatalog();
const soiById=new Map(soiCatalog.map(entry=>[entry.bodyId,entry] as const));
let planetLodManager:PlanetLodManager|null=null;
let lastSurfaceUpgradeCheck=0;
const surfaceStreamingTask=new SurfaceStreamingTaskController();
let foregroundRasterizationOwnerId:string|null=null;
const upgradedSurfaceIds=new Set<string>();
// Keep a completed surface resident briefly after it leaves the strict admission window.
const surfaceLastEligibleAt=new Map<string,number>();
// CPU-compressed cache and estimated GPU residency have independent budgets.
const surfaceCache=new CompressedSurfaceCache(192*1024*1024);
// This is the outer edge of the loaded heliocentric planetary domain, not a fabricated physical stellar SOI.
const STAR_SYSTEM_SURFACE_PREFETCH_RADIUS_M=Math.max(...allPlanets.filter(body=>body.parentId==="sun").map(body=>body.aM*(1+body.e)+(soiById.get(body.id)?.soiRadiusM??0)))*1.05;
let lastBackgroundRasterizationCheck=0;
let backgroundRasterizationBusy=false;
let backgroundRasterizationStorageAvailable=true;
let backgroundRasterizationController:AbortController|null=null;
let backgroundRasterizationBodyId:string|null=null;
let backgroundRasterizationOwnerId:string|null=null;
let backgroundRasterizationTask:Promise<void>|null=null;
let ktx2SurfaceRenderer:Ktx2PlanetSurfaceRenderer|null=null;
const SURFACE_GPU_BUDGET_BYTES=1024*1024*1024;
const surfaceGpuBudget=new SurfaceGpuBudget(SURFACE_GPU_BUDGET_BYTES);
function currentSurfaceGpuBytes():number {
  return surfaceGpuBudget.usedBytes;
}
const lodDebugOverlay=document.createElement("div");lodDebugOverlay.className="lod-debug-overlay";lodDebugOverlay.hidden=true;if(lodDebugEnabled){lodDebugOverlay.hidden=false;host.append(lodDebugOverlay);}
let lastLodStatsUpdate=0;
const soiPanel=document.createElement("div");soiPanel.className="soi-panel";soiPanel.setAttribute("aria-live","polite");host.append(soiPanel);
let lastSOIPanelId:string|null=null;
const orbitVisibilityStates=new Map<string,boolean>();
function bodyWorldPosition(id:string,time:number):THREE.Vector3 {
  const index=nBodyIndex.get(id);
  if(index!==undefined){const p=nBodyState.positions[index];return new THREE.Vector3(p.x/AU,p.y/AU,p.z/AU);}
  const planet=parentById.get(id);
  if(planet){const p=orbitalPosition(planet,time);return new THREE.Vector3(p.x/AU,p.y/AU,p.z/AU);}
  const moon=SATELLITES.find(x=>x.id===id);
  if(moon){const parent=bodyWorldPosition(moon.parentId,time);const p=satelliteOrbitalPosition(moon,time);return parent.add(new THREE.Vector3(p.x/AU,p.y/AU,p.z/AU));}
  return new THREE.Vector3();
}
function teleportTo(id:string):void {
  const data=allPlanets.find(x=>x.id===id)??SATELLITES.find(x=>x.id===id);
  const radius=data?bodyRadius(data):SUN_RADIUS/AU;
  // Match Cosmo-riders: focus the selected body immediately, without a camera transition.
  focusId=id;
  target.copy(bodyWorldPosition(id,simulatedSeconds));
  distance=Math.max(radius*18,1e-9);
  navWindow.hidden=true;navOpen.classList.remove("active");
}
function makeNavRow(id:string,name:string,kind:string,indent=false):HTMLButtonElement {
  const button=document.createElement("button");button.type="button";button.className="nav-row"+(indent?" satellite-row":"");
  button.innerHTML=`<span class="nav-kind">${kind}</span><span class="nav-name"></span><span class="nav-jump">↗</span>`;
  button.querySelector(".nav-name")!.textContent=name;
  button.addEventListener("click",()=>teleportTo(id));return button;
}
function renderMenu():void {
  menuContent.replaceChildren();
  const title=document.createElement("div");title.className="menu-section-title";title.textContent="НАВИГАЦИЯ ПО СИСТЕМЕ";menuContent.append(title);
  menuContent.append(makeNavRow("sun","Солнце","★"));
  for(const planet of allPlanets){
    const group=document.createElement("div");group.className="nav-group";
    const row=makeNavRow(planet.id,planet.name,"●");group.append(row);
    const moons=SATELLITES.filter(m=>m.parentId===planet.id);
    if(moons.length){
      const sub=document.createElement("div");sub.className="nav-sublist";
      for(const moon of moons)sub.append(makeNavRow(moon.id,moon.name,"◦",true));
      group.append(sub);
    }
    menuContent.append(group);
  }
  const toggles=document.createElement("div");toggles.className="menu-toggles";
  toggles.innerHTML='<label><input id="show-orbits" type="checkbox" checked> Линии орбит</label><label><input id="show-labels" type="checkbox" checked> Названия объектов</label>';
  menuContent.append(toggles);
  const orbitToggle=toggles.querySelector<HTMLInputElement>("#show-orbits")!;
  const labelToggle=toggles.querySelector<HTMLInputElement>("#show-labels")!;
  orbitToggle.addEventListener("change",()=>{orbitsVisible=orbitToggle.checked;});
  labelToggle.addEventListener("change",()=>{labelsVisible=labelToggle.checked;});
}
renderMenu();
menuOpen.addEventListener("click",()=>{menuWindow.hidden=false;menuOpen.classList.add("active");});
document.querySelector<HTMLButtonElement>("[data-close-menu]")?.addEventListener("click",()=>{menuWindow.hidden=true;menuOpen.classList.remove("active");});
navOpen.addEventListener("click",()=>{navWindow.hidden=false;navOpen.classList.add("active");});
navClose.addEventListener("click",()=>{navWindow.hidden=true;navOpen.classList.remove("active");});
speedSelect.addEventListener("change",()=>timeScale=Number(speedSelect.value));
let windowDrag:{x:number;y:number}|null=null;
dragHandle.addEventListener("pointerdown",(e:PointerEvent)=>{if((e.target as HTMLElement).closest("button"))return;const r=navWindow.getBoundingClientRect();windowDrag={x:e.clientX-r.left,y:e.clientY-r.top};dragHandle.setPointerCapture(e.pointerId);});
dragHandle.addEventListener("pointermove",(e:PointerEvent)=>{if(!windowDrag)return;navWindow.style.left=`${Math.max(68,Math.min(innerWidth-150,e.clientX-windowDrag.x))}px`;navWindow.style.top=`${Math.max(68,Math.min(innerHeight-80,e.clientY-windowDrag.y))}px`;});
dragHandle.addEventListener("pointerup",()=>windowDrag=null);dragHandle.addEventListener("pointercancel",()=>windowDrag=null);

renderer.domElement.addEventListener("contextmenu",(e:MouseEvent)=>e.preventDefault());
renderer.domElement.addEventListener("pointerdown",(e:PointerEvent)=>{
  if(![0,1,2].includes(e.button))return;e.preventDefault();
  drag={x:e.clientX,y:e.clientY,button:e.button,pointerId:e.pointerId,moved:false};
  renderer.domElement.setPointerCapture(e.pointerId);
});
renderer.domElement.addEventListener("pointermove",(e:PointerEvent)=>{
  if(!drag||drag.pointerId!==e.pointerId)return;
  const dx=e.clientX-drag.x,dy=e.clientY-drag.y;drag.moved ||= Math.hypot(dx,dy)>3;
  if(drag.button===2){yaw-=dx*.006;pitch=THREE.MathUtils.clamp(pitch+dy*.006,-1.48,1.48);}
  else if(drag.button===1){
    const s=2*distance*Math.tan(Math.PI/6)/Math.max(1,host.clientHeight);
    const right=new THREE.Vector3(Math.cos(yaw),0,-Math.sin(yaw));
    const up=new THREE.Vector3(-Math.sin(yaw)*Math.sin(pitch),Math.cos(pitch),-Math.cos(yaw)*Math.sin(pitch));
    target.addScaledVector(right,-dx*s).addScaledVector(up,dy*s);focusId=null;
  }
  drag.x=e.clientX;drag.y=e.clientY;
});
renderer.domElement.addEventListener("pointerup",(e:PointerEvent)=>{if(!drag||drag.pointerId!==e.pointerId)return;if(!drag.moved&&drag.button===0)pickPlanet(e);drag=null;});
renderer.domElement.addEventListener("pointercancel",()=>drag=null);
renderer.domElement.addEventListener("wheel",(e:WheelEvent)=>{
  e.preventDefault();
  const focusedBody=focusId?allPlanets.find(body=>body.id===focusId)??SATELLITES.find(body=>body.id===focusId):undefined;
  const minimumSurfaceDistance=focusedBody?(focusedBody.radiusM+32_500)/AU:1e-10;
  distance=THREE.MathUtils.clamp(distance*Math.exp(e.deltaY*.001),minimumSurfaceDistance,1e4);
},{passive:false});
renderer.domElement.addEventListener("keydown",(e:KeyboardEvent)=>{if(e.key==="Home"){target.set(0,0,0);yaw=defaultYaw;pitch=defaultPitch;distance=defaultDistance;focusId=null;}});

function pickPlanet(e:PointerEvent):void {
  const rect=renderer.domElement.getBoundingClientRect(),mouse=new THREE.Vector2((e.clientX-rect.left)/rect.width*2-1,-(e.clientY-rect.top)/rect.height*2+1);
  raycaster.setFromCamera(mouse,camera);const hits=raycaster.intersectObjects([...Array.from(planetVisuals.values(),v=>v.mesh),...Array.from(satelliteVisuals.values(),v=>v.mesh)]);
  if(hits.length){const id=[...planetVisuals.entries()].find(([,v])=>v.mesh===hits[0].object)?.[0]??[...satelliteVisuals.entries()].find(([,v])=>v.mesh===hits[0].object)?.[0];if(id)teleportTo(id);}
}
const raycaster=new THREE.Raycaster();
function update(now:number):void {
  const dt=Math.min(.1,(now-lastFrame)/1000);lastFrame=now;
  if(now-lastGameStateSave>=2000){lastGameStateSave=now;void persistCurrentGameState();}const elapsed=dt*timeScale;simulatedSeconds+=elapsed;if(elapsed!==0)nBodyState=advanceNBodyState(nBodyState,elapsed,N_BODY_MAX_STEP_SECONDS);
  if(focusId)target.copy(bodyWorldPosition(focusId,simulatedSeconds));
  if(now-lastFocusAssetStatusUpdate>=300){
    lastFocusAssetStatusUpdate=now;
    const focusedBody=focusId?allPlanets.find(body=>body.id===focusId)??SATELLITES.find(body=>body.id===focusId):undefined;
    if(!focusId||!focusedBody){focusAssetStatus.textContent="FOCUS: NONE · NO BODY SELECTED";}
    else if(focusId==="sun"){focusAssetStatus.textContent="FOCUS: SUN · STELLAR MESH + LIGHTING ACTIVE";}
    else{
      const id=focusedBody.id.toLowerCase();
      const rendered=firstRenderedSurfaceIds.has(focusedBody.id);
      const highResolution=upgradedSurfaceIds.has(focusedBody.id);
      const resolution=highResolution?(focusedBody.id==="earth"||focusedBody.id==="mars"?8192:2048):256;
      const visual=planetVisuals.get(focusedBody.id)??satelliteVisuals.get(focusedBody.id);
      const atmosphereState=hasAtmosphere(focusedBody.id)?(visual?.mesh.userData.atmosphereShell?"ATMOSPHERE ACTIVE":"ATMOSPHERE WAITING"):"NO ATMOSPHERE";
      const parentId=SATELLITES.some(entry=>entry.id===focusedBody.id)?focusedBody.parentId:null;
      const parentReady=parentId?firstRenderedSurfaceIds.has(parentId):true;
      const state=!rendered?"RENDERING BASE SURFACE":highResolution?"MAX SURFACE READY · GPU RESIDENT":"BASE SURFACE READY · HIGH-RES STREAM PENDING";
      const detail=highResolution?`${resolution}PX · GPU ACTIVE`: "256PX · GPU ACTIVE";
      focusAssetStatus.textContent=`FOCUS: ${id.toUpperCase()} · ${state} · ${detail} · ${atmosphereState}${parentId&&!parentReady?" · PARENT PENDING":""}`;
    }
  }
    origin.copy(target);
    const focusedSOI=focusId?soiById.get(focusId):undefined;
    if(focusedSOI){
      const soiAU=focusedSOI.soiRadiusM/AU,hillAU=focusedSOI.hillRadiusM/AU;
      if(lastSOIPanelId!==focusedSOI.bodyId){soiPanel.innerHTML="<strong>СФЕРА ТЯГОТЕНИЯ · "+focusedSOI.bodyId.toUpperCase()+"</strong><span>SOI (Лаплас): "+soiAU.toFixed(6)+" AU · "+(focusedSOI.soiRadiusM/1000).toLocaleString("ru-RU",{maximumFractionDigits:0})+" км</span><span>Сфера Хилла: "+hillAU.toFixed(6)+" AU · "+(focusedSOI.hillRadiusM/1000).toLocaleString("ru-RU",{maximumFractionDigits:0})+" км</span><small>Навигационная граница · N-body-гравитация остаётся непрерывной</small>";lastSOIPanelId=focusedSOI.bodyId;}
      soiPanel.hidden=false;
    }else{soiPanel.hidden=true;lastSOIPanelId=null;}
  const spinQuaternion=new THREE.Quaternion(),localSpinAxis=new THREE.Vector3(0,1,0);
  for(const [id,v] of planetVisuals){
    const p=bodyWorldPosition(id,simulatedSeconds).sub(origin);
    v.mesh.position.copy(p);
    spinQuaternion.setFromAxisAngle(localSpinAxis,planetaryRotationAngle(id,simulatedSeconds));
    v.mesh.quaternion.copy(v.rotationAxis).multiply(spinQuaternion);
    v.orbit.position.copy(bodyWorldPosition("sun",simulatedSeconds).sub(origin));
    refreshOrbit(v.orbit,id,"sun");
  }
  for(const [id,v] of satelliteVisuals){
    const p=bodyWorldPosition(id,simulatedSeconds).sub(origin);v.mesh.position.copy(p);
    const parent=bodyWorldPosition(v.data.parentId,simulatedSeconds).sub(origin);v.orbit.position.copy(parent);
    refreshOrbit(v.orbit,id,v.data.parentId);
    const spinPeriod=v.data.rotationPeriodSeconds;
    if(spinPeriod!==null){
      const phase=(v.data.meanAnomalyRad+v.data.argumentRad+v.data.nodeRad)+v.data.rotationDirection*2*Math.PI*simulatedSeconds/spinPeriod;
      spinQuaternion.setFromAxisAngle(localSpinAxis,phase);
      v.mesh.quaternion.copy(v.rotationAxis).multiply(spinQuaternion);
    }else v.mesh.quaternion.copy(v.rotationAxis);
  }
  sunMesh.position.copy(origin).multiplyScalar(-1);
  // The star direction changes as bodies orbit. Refresh atmospheric scattering
  // uniforms every frame for both primary planets and their satellites.
  for(const visual of planetVisuals.values()){
    if(visual.mesh.userData.atmosphereShell)updatePlanetAtmosphere(visual.mesh,sunMesh.position);
  }
  for(const visual of satelliteVisuals.values()){
    if(visual.mesh.userData.atmosphereShell)updatePlanetAtmosphere(visual.mesh,sunMesh.position);
  }
  const cp=Math.cos(pitch);
  camera.position.set(distance*cp*Math.sin(yaw),distance*Math.sin(pitch),distance*cp*Math.cos(yaw));
  // A focused moon still renders its parent planet and the full local moon system.
  // Keep the depth buffer local to that system instead of spanning 100 AU: the
  // enormous near/far ratio causes precision loss and z-fighting on distant planet surfaces.
  const depthFocusedSatellite=focusId?SATELLITES.find(body=>body.id===focusId):undefined;
  const depthPrimaryId=depthFocusedSatellite?.parentId??(focusId&&parentById.has(focusId)?focusId:null);
  const depthPrimary=depthPrimaryId?parentById.get(depthPrimaryId):undefined;
  const depthPrimaryVisual=depthPrimaryId?planetVisuals.get(depthPrimaryId):undefined;
  const depthFocusBody=focusId?allPlanets.find(body=>body.id===focusId)??depthFocusedSatellite:undefined;
  const depthFocusRadiusAU=depthFocusBody?depthFocusBody.radiusM/AU:0;
  const depthSurfaceGapAU=depthFocusBody?Math.max(1e-9,distance-depthFocusRadiusAU):distance;
  const depthSystemRadiusAU=depthPrimaryId?SATELLITES.filter(body=>body.parentId===depthPrimaryId).reduce((maximum,body)=>Math.max(maximum,body.aM*(1+body.e)/AU),0):0;
  const depthPrimaryDistanceAU=depthPrimaryVisual?camera.position.distanceTo(depthPrimaryVisual.mesh.position):0;
  // Keep the near plane in front of the camera but safely inside the surface gap
  // at maximum zoom, so close-up terrain is not clipped.
  camera.near=Math.max(1e-9,Math.min(1e-5,distance*.005,depthSurfaceGapAU*.25));
  // Keep the Sun inside the camera frustum even when focusing a planet or moon.
  // The local focused-system far plane previously clipped the star disk and its
  // sunflare, while the independent point light continued illuminating surfaces.
  const starVisualDistanceAU=camera.position.distanceTo(sunMesh.position);
  const starVisualFar=starVisualDistanceAU+SUN_RADIUS/AU*4;
  camera.far=depthPrimary&&depthPrimaryVisual
    ?Math.max(camera.near*10000,distance*8,depthPrimaryDistanceAU+depthSystemRadiusAU*1.6+(depthPrimary.radiusM/AU)*4,starVisualFar)
    :Math.max(100,distance*5+50,starVisualFar);
  camera.updateProjectionMatrix();camera.lookAt(0,0,0);
  if(!unlitSurfaceDebug){void upgradeVisibleSOISurface(now);}
  // The active high-detail render domain is the nearest star-orbiting planet's
  // Laplace SOI. All its satellites and ring systems share the same GPU residency.
  let activePrimarySOI:string|null=null;
  let activeSOIRadius=Number.POSITIVE_INFINITY;
  for(const primary of allPlanets){
    if(primary.parentId!=="sun")continue;
    const soi=soiById.get(primary.id),visual=planetVisuals.get(primary.id);
    if(!soi||!visual)continue;
    const cameraDistanceM=camera.position.distanceTo(visual.mesh.position)*AU;
    if(cameraDistanceM<=soi.soiRadiusM&&soi.soiRadiusM<activeSOIRadius){
      activePrimarySOI=primary.id;
      activeSOIRadius=soi.soiRadiusM;
    }
  }
  // High-resolution rasterization is completed before entering the 3D scene.
  // Gameplay only restores cached rasters, encodes Basis and uploads GPU textures.
  planetLodManager?.update(camera.position,activePrimarySOI,dt,Math.max(1,host.clientHeight),camera.fov);
  if(lodDebugEnabled&&now-lastLodStatsUpdate>=500){
    lastLodStatsUpdate=now;
    const stats=planetLodManager?.getPerformanceStats();
    if(stats)lodDebugOverlay.textContent=[
      "ASTR LOD PROFILER",
      "FPS: "+(1/Math.max(dt,1e-6)).toFixed(1),
      "Bodies: "+stats.activeBodies+" · tiles: "+stats.activeTiles,
      "Worker queue: "+stats.queuedRequests+" · generated: "+stats.generatedTiles,
      "CPU cache: "+(stats.cachedBytes/1048576).toFixed(1)+" MiB · GPU geometry est.: "+(stats.estimatedGpuBytes/1048576).toFixed(1)+" MiB",
      "Merged bodies: "+stats.mergedBodies
    ].join("\n");
  }
  // Ring systems keep a light far-view mesh; detailed annuli are GPU-resident
  // only while the camera is inside that planet's SOI and return to CPU cache on exit.
  for(const [planetId,visual] of planetVisuals){
    const ringDetailActive=planetId===activePrimarySOI;
    for(const child of visual.mesh.children){
      const ringData=child.userData.ringLod as {innerRadius:number;outerRadius:number;baseGeometry:THREE.BufferGeometry;highGeometry:THREE.BufferGeometry|null}|undefined;
      if(!ringData)continue;
      if(ringDetailActive){
        if(!ringData.highGeometry)ringData.highGeometry=new THREE.RingGeometry(ringData.innerRadius,ringData.outerRadius,256);
        if(child instanceof THREE.Mesh&&child.geometry!==ringData.highGeometry)child.geometry=ringData.highGeometry;
      }else if(child instanceof THREE.Mesh&&child.geometry!==ringData.baseGeometry){
        child.geometry=ringData.baseGeometry;
        ringData.highGeometry?.dispose();
      }
    }
  }
  // The star follows the camera-relative origin. decay=0 intentionally keeps
  // its illumination stable across AU-scale distances and prevents black planets.
  sunLight.position.copy(sunMesh.position);
  // Labels use Cosmo-riders' per-body distance curves; planetary orbit lines share one zoom curve.
  const viewportHeight=Math.max(1,host.clientHeight);
  const heliocentricFade=focusId==="sun"?1:heliocentricVisibility(distance);
  for(const [id,v] of planetVisuals){
    const sunPosition=bodyWorldPosition("sun",simulatedSeconds).sub(origin);
    const parentDistance=camera.position.distanceTo(sunPosition);
    const projected=projectedOrbitRadius(v.data.aM/AU,viewportHeight,parentDistance);
    const visibility=projectedOrbitVisibility(projected,orbitVisibilityStates.get(id));
    orbitVisibilityStates.set(id,visibility.visible);
    // Planet names use the exact same distance fade and screen-space visibility as their orbit.
    const labelOpacity=labelsVisible&&visibility.visible?heliocentricFade*visibility.opacity:0;
    v.label.element.style.opacity=String(labelOpacity);
    const opacity=orbitsVisible&&visibility.visible?heliocentricFade*visibility.opacity*.28:0;
    const material=v.orbit.material as THREE.LineBasicMaterial;
    material.opacity=opacity;v.orbit.visible=opacity>0.001;
  }
  const focusedMoon=focusId?satelliteVisuals.get(focusId):undefined;
  const focusedMoonDistance=focusedMoon?camera.position.distanceTo(focusedMoon.mesh.position):0;
  // The whole moon system appears together only after the camera clears the focused-moon distance threshold.
  const focusedSystemFade=focusedMoon?satelliteOrbitFocusVisibility(focusedMoonDistance):0;
  for(const [id,v] of satelliteVisuals){
    const focusedPlanet=v.data.parentId===focusId;
    const focusedSatellite=id===focusId;
    const sameSatelliteSystem=!!focusedMoon&&v.data.parentId===focusedMoon.data.parentId;
    const parent=bodyWorldPosition(v.data.parentId,simulatedSeconds).sub(origin);
    const parentDistance=camera.position.distanceTo(parent);
    const projected=projectedOrbitRadius(v.data.aM/AU,viewportHeight,parentDistance);
    const visibility=projectedOrbitVisibility(projected,orbitVisibilityStates.get(id));
    orbitVisibilityStates.set(id,visibility.visible);
    // On moon focus, every satellite label in the same planetary system shares one visibility threshold.
    const moonSystemOpacity=sameSatelliteSystem?focusedSystemFade:0;
    const labelOpacity=labelsVisible&&sameSatelliteSystem?moonSystemOpacity:labelsVisible&&focusedPlanet&&visibility.visible?visibility.opacity:0;
    v.label.element.style.opacity=String(labelOpacity);
    // Planet focus keeps all its moon orbits visible; moon focus reveals the entire parent system together.
    const orbitValid=v.orbit.userData.orbitValid!==false;
    const orbitOpacity=orbitValid?(focusedPlanet?0.25:sameSatelliteSystem?moonSystemOpacity*0.25:0):0;
    const material=v.orbit.material as THREE.LineBasicMaterial;
    material.opacity=orbitsVisible?orbitOpacity:0;
    v.orbit.visible=orbitsVisible&&orbitOpacity>0.001;
  }
  const date=new Date(Date.UTC(2000,0,1,12)+simulatedSeconds*1000);clock.textContent=date.toISOString().replace("T"," ").slice(0,19)+" UTC";
  // ASTR uses render time for optical animation; zoom-dependent sizing is evaluated from the live camera/star distance.
  nearestStarGlare.update(
    camera,
    [{position:sunMesh.position,radius:SUN_RADIUS/AU,luminosity:1}],
    Math.max(1,host.clientHeight),
    [...Array.from(planetVisuals.values(),v=>v.mesh),...Array.from(satelliteVisuals.values(),v=>v.mesh)],
    now / 1000,
  );
  renderer.render(scene,camera);labels.render(scene,camera);requestAnimationFrame(update);
}
const observer=new ResizeObserver(()=>{
  const {width:w,height:h}=getSafeRenderSize();
  camera.aspect=w/h;camera.updateProjectionMatrix();
  renderer.setSize(w,h,false);labels.setSize(w,h);
});
window.addEventListener("resize",()=>{
  const {width:w,height:h}=getSafeRenderSize();
  camera.aspect=w/h;camera.updateProjectionMatrix();
  renderer.setSize(w,h,false);labels.setSize(w,h);
});observer.observe(host);
status.innerHTML='<span class="engine-status-line"><span class="status-dot"></span> THREE.JS · WEBGPU / WEBGL2 FALLBACK</span>';
function monitorSurfaceFirstRender(mesh:THREE.Mesh,bodyId:string,resolution:number):void{
  const materials=Array.isArray(mesh.material)?mesh.material:[];
  const geometry=mesh.userData.highSurfaceGeometry as THREE.BufferGeometry|undefined;
  const colorMaps=materials.filter(material=>material instanceof THREE.MeshStandardMaterial&&material.map!==null).length;
  console.info(`[Astral] Surface ${bodyId} KTX2 committed: ${resolution}px; ${materials.length} tile materials, ${geometry?.groups.length??0} geometry groups, ${colorMaps} color maps. Waiting for first rendered frame.`);
  const previous=mesh.onAfterRender;
  let confirmed=false;
  const observer:typeof mesh.onAfterRender=(activeRenderer,activeScene,activeCamera,activeGeometry,activeMaterial,group)=>{
    previous.call(mesh,activeRenderer,activeScene,activeCamera,activeGeometry,activeMaterial,group);
    if(confirmed)return;
    confirmed=true;
    firstRenderedSurfaceIds.add(bodyId);
    console.info(`[Astral] Surface ${bodyId} first rendered successfully at ${resolution}px.`);
    if(mesh.onAfterRender===observer)mesh.onAfterRender=previous;
  };
  mesh.onAfterRender=observer;
}
let lastGameStateSave=0;
let gameStateSaveBusy=false;
let gameSessionStarted=false;
async function persistCurrentGameState():Promise<void>{
  if(!gameSessionStarted||gameStateSaveBusy)return;
  gameStateSaveBusy=true;
  try{
    const saved=await saveAstralGameState({
      version:1,systemId:STAR_SYSTEM_ID,savedAt:Date.now(),simulatedSeconds,timeScale,
      nBody:{
        ids:[...(nBodyState.ids??[])],masses:[...nBodyState.masses],
        positions:nBodyState.positions.map(position=>[position.x,position.y,position.z] as [number,number,number]),
        velocities:nBodyState.velocities.map(velocity=>[velocity.x,velocity.y,velocity.z] as [number,number,number])
      },
      camera:{yaw,pitch,distance,target:[target.x,target.y,target.z],focusId},
      orbitsVisible,labelsVisible
    });
    localSaveStatus.textContent=saved?"LOCAL SAVE · "+STAR_SYSTEM_ID.toUpperCase()+" · SAVED":"LOCAL SAVE · UNAVAILABLE";
  }finally{gameStateSaveBusy=false;}
}
async function restoreSavedGameState():Promise<void>{
  const saved=await loadAstralGameState(STAR_SYSTEM_ID);
  if(!saved)return;
  if(saved.nBody.ids.join("|")===((nBodyState.ids??[]).join("|"))){
    nBodyState={
      ids:[...saved.nBody.ids],masses:[...saved.nBody.masses],
      positions:saved.nBody.positions.map(([x,y,z])=>({x,y,z})),
      velocities:saved.nBody.velocities.map(([x,y,z])=>({x,y,z}))
    };
  }
  simulatedSeconds=saved.simulatedSeconds;
  timeScale=saved.timeScale;
  speedSelect.value=String(timeScale);
  yaw=saved.camera.yaw;
  pitch=saved.camera.pitch;
  distance=saved.camera.distance;
  target.set(saved.camera.target[0],saved.camera.target[1],saved.camera.target[2]);
  const savedFocus=saved.camera.focusId;
  focusId=savedFocus==="sun"||allPlanets.some(body=>body.id===savedFocus)||SATELLITES.some(body=>body.id===savedFocus)?savedFocus:null;
  orbitsVisible=saved.orbitsVisible;
  labelsVisible=saved.labelsVisible;
  const orbitToggle=document.querySelector<HTMLInputElement>("#show-orbits");
  const labelToggle=document.querySelector<HTMLInputElement>("#show-labels");
  if(orbitToggle)orbitToggle.checked=orbitsVisible;
  if(labelToggle)labelToggle.checked=labelsVisible;
  console.info("[Astral] Local game state restored: "+STAR_SYSTEM_ID+" · "+new Date(saved.savedAt).toISOString()+".");
}
window.addEventListener("pagehide",()=>{void persistCurrentGameState();});
document.addEventListener("visibilitychange",()=>{if(document.visibilityState==="hidden")void persistCurrentGameState();});

async function start():Promise<void>{
  enterGameButton.disabled=true;
  enterGameButton.textContent="ЗАПУСК...";
  startProgress.textContent="Подготовка графического движка и ресурсов сцены";
  status.innerHTML='<span class="engine-status-line"><span class="status-dot"></span> ЗАГРУЗКА СЦЕНЫ</span>';
  try{
    startProgress.textContent="Подготовка локального хранилища Солнечной системы";
    const preparation=await prepareStarSystemSurfaces([...allPlanets,...SATELLITES],STAR_SYSTEM_ID,surfaceCache,progress=>{
      startProgress.textContent="РАСТЕРИЗАЦИЯ "+progress.bodyName.toUpperCase()+" · "+progress.percent+"% · ОБЪЕКТ "+progress.bodyIndex+"/"+progress.bodyCount+" · ГОТОВО "+progress.completedBodies;
    });
    console.info("[Astral] Pre-game surface preparation complete: "+preparation.completedBodies+" bodies; "+preparation.reusedBodies+" reused from IndexedDB.");
    startProgress.textContent="Подготовка базовых поверхностей 3D-сцены";
    await initializeSceneAssets();
    if(lodEnabled){startProgress.textContent="Загрузка планетарной системы детализации";await initializeAstrLodWasm();planetLodManager=new PlanetLodManager(lodBodyEntries);}
    startProgress.textContent="Инициализация WebGPU / WebGL и загрузка текстур";
    await renderer.init();
    ktx2SurfaceRenderer=new Ktx2PlanetSurfaceRenderer(new URL("basis/",document.baseURI).toString());
    ktx2SurfaceRenderer.initialize(renderer);
    const backendName=renderer.backend?.constructor?.name??"AUTO";
    const backendLabel=backendName.toLowerCase().includes("webgpu")?"WEBGPU":"WEBGL2 / AUTO BACKEND";
    status.innerHTML='<span class="engine-status-line"><span class="status-dot"></span> THREE.JS · '+backendLabel+(lodEnabled?" · STREAMED LOD":" · BASE SURFACE")+'</span>';
    status.append(textureUpgradeStatus);
    status.append(focusAssetStatus);
    status.append(localSaveStatus);
    for(const [id,visual] of [...planetVisuals.entries(),...satelliteVisuals.entries()])monitorSurfaceFirstRender(visual.mesh,id,256);
    if(lodDebugEnabled)lodDebugOverlay.textContent=[
      "ASTR RENDER DIAGNOSTICS",
      "Backend: "+backendLabel,
      "Surface: "+(unlitSurfaceDebug?"UNLIT / MAP ONLY":"LIT / STANDARD"),
      "Streamed LOD: "+(lodEnabled?"ON":"OFF (base sphere)")
    ].join("\n");
    await restoreSavedGameState();
    gameSessionStarted=true;
    requestAnimationFrame(update);
    startScreen.hidden=true;
    textureUpgradeStatus.textContent="SURFACE: WAITING FOR BODY IN VIEW + SOI";
  }
  catch(error){
    enterGameButton.disabled=false;
    enterGameButton.textContent="ПОВТОРИТЬ ЗАПУСК";
    startProgress.textContent="Ошибка загрузки: "+(error instanceof Error?error.message:String(error));
    status.textContent="ОШИБКА РЕНДЕРЕРА";
    const panel=document.createElement("div");
    panel.className="renderer-error";
    panel.setAttribute("role","alert");
    const heading=document.createElement("strong");
    heading.textContent="Не удалось запустить 3D-сцену";
    const detail=document.createElement("span");
    detail.textContent=error instanceof Error?error.message:String(error);
    panel.append(heading,detail);
    host.append(panel);
    console.error("Astral renderer initialization failed",error);
  }
}

// Surface generation is a durable background job once started. Camera movement and
// navigation no longer abort rasterization/encoding; completed KTX2 data is cached
// first, and GPU residency is independently reconciled by the normal SOI sweep.

async function upgradeVisibleSOISurface(now:number):Promise<void> {
  if(surfaceStreamingTask.isBusy||now-lastSurfaceUpgradeCheck<350)return;
  lastSurfaceUpgradeCheck=now;
  const viewportWidth=Math.max(1,host.clientWidth);
  const viewportHeight=Math.max(1,host.clientHeight);
  const cameraForward=new THREE.Vector3();
  camera.updateMatrixWorld(true);
  camera.getWorldDirection(cameraForward);

  // A focused moon pins its primary planet in GPU memory: the primary is rendered
  // first and remains resident while the player explores the satellite system.
  const focusedSatellite=SATELLITES.find(entry=>entry.id===focusId);
  const focusedParentId=focusedSatellite?.parentId??null;
  for(const id of [...upgradedSurfaceIds]){
    const body=allPlanets.find(entry=>entry.id===id)??SATELLITES.find(entry=>entry.id===id);
    const visual=planetVisuals.get(id)??satelliteVisuals.get(id);
    const soi=soiById.get(id);
    if(!body||!visual||!soi)continue;
    if(id===focusedParentId){
      surfaceLastEligibleAt.set(id,now);
      surfaceCache.touch(surfaceCacheKey(id));
      surfaceGpuBudget.touch(id);
      continue;
    }
    const toBody=visual.mesh.position.clone().sub(camera.position);
    const distanceAU=toBody.length();
    const distanceM=distanceAU*AU;
    const alignment=distanceAU>0?cameraForward.dot(toBody.clone().multiplyScalar(1/distanceAU)):0;
    const minimumProjectedRadius=id==="earth"||id==="mars"?96:24;
    const projectedRadius=distanceAU>0?(body.radiusM/AU)*viewportHeight/
      (2*Math.tan(THREE.MathUtils.degToRad(camera.fov/2))*distanceAU):0;
    const center=visual.mesh.position.clone().project(camera);
    const radiusNdcY=projectedRadius*2/viewportHeight;
    const radiusNdcX=radiusNdcY*viewportHeight/viewportWidth;
    const onScreen=center.z>=-1&&center.z<=1&&
      Math.abs(center.x)<=1+radiusNdcX&&Math.abs(center.y)<=1+radiusNdcY;
    const stillUseful=isSurfaceViewEligible({
      distanceM,
      soiRadiusM:soi.soiRadiusM,
      alignment,
      projectedRadius,
      minimumProjectedRadius:minimumProjectedRadius*0.55,
      onScreen
    },1.2);
    if(stillUseful){
      surfaceLastEligibleAt.set(id,now);
      surfaceCache.touch(surfaceCacheKey(id));
      surfaceGpuBudget.touch(id);
      continue;
    }
    const lastEligible=surfaceLastEligibleAt.get(id)??now;
    if(now-lastEligible<2200)continue;
    if(downgradePlanetTexture(visual.mesh,id,surfaceCache)){
      upgradedSurfaceIds.delete(id);
      surfaceLastEligibleAt.delete(id);
      surfaceGpuBudget.remove(id);
      console.info(`[Astral] High-resolution GPU surface evicted after 2.2s outside the retention window: ${id}; estimated GPU surfaces ${(currentSurfaceGpuBytes()/1048576).toFixed(1)} MiB / 1024 MiB; compressed RAM cache ${(surfaceCache.sizeBytes/1048576).toFixed(1)} MiB / 192 MiB; decoded source RAM ${(surfaceCache.decodedSizeBytes/1048576).toFixed(1)} MiB.`);
    }
  }

  const candidates:Array<{body:OrbitalBody;mesh:THREE.Mesh;alignment:number;projectedRadius:number;resolution:number}>=[];
  for(const body of [...allPlanets,...SATELLITES]){
    if(upgradedSurfaceIds.has(body.id))continue;
    const targetResolution=body.id==="earth"||body.id==="mars"?8192:4096;
    const minimumProjectedRadius=body.id==="earth"||body.id==="mars"?96:24;
    const soi=soiById.get(body.id);
    const visual=planetVisuals.get(body.id)??satelliteVisuals.get(body.id);
    if(!soi||!visual)continue;
    const toBody=visual.mesh.position.clone().sub(camera.position);
    const distanceAU=toBody.length();
    if(distanceAU<=0)continue;
    const distanceM=distanceAU*AU;
    // A body can receive its high-resolution surface only while the camera is inside
    // that body's own Laplace sphere, not merely inside the planetary system.
    toBody.multiplyScalar(1/distanceAU);
    const alignment=cameraForward.dot(toBody);
    const projectedRadius=(body.radiusM/AU)*viewportHeight/
      (2*Math.tan(THREE.MathUtils.degToRad(camera.fov/2))*distanceAU);
    const center=visual.mesh.position.clone().project(camera);
    const radiusNdcY=projectedRadius*2/viewportHeight;
    const radiusNdcX=radiusNdcY*viewportHeight/viewportWidth;
    const onScreen=center.z>=-1&&center.z<=1&&
      Math.abs(center.x)<=1+radiusNdcX&&Math.abs(center.y)<=1+radiusNdcY;
    if(!isSurfaceViewEligible({distanceM,soiRadiusM:soi.soiRadiusM,alignment,projectedRadius,minimumProjectedRadius,onScreen}))continue;
    candidates.push({body,mesh:visual.mesh,alignment,projectedRadius,resolution:targetResolution});
  }
  if(!candidates.length)return;
  // When focused on a satellite, stream its parent planet first. Once the
  // primary surface is resident, the satellite becomes the foreground target.
  const parentCandidate=focusedParentId?candidates.find(entry=>entry.body.id===focusedParentId):undefined;
  const selected=parentCandidate??rankSurfaceCandidates(candidates)[0];
  // A visible planet inside its own SOI always preempts low-priority system prefetch.
  if(backgroundRasterizationController&&!backgroundRasterizationController.signal.aborted){
    console.info(`[Astral] Pausing background rasterization for priority planet ${selected.body.id}.`);
    backgroundRasterizationController.abort();
    await backgroundRasterizationTask?.catch(()=>undefined);
  }
  // Never evict resident surfaces while another body's streaming task owns the
  // single upload slot. Otherwise a busy frame could downgrade planets needlessly.
  if(surfaceStreamingTask.isBusy){
    textureUpgradeStatus.textContent=`SURFACE QUEUE BUSY · ${selected.body.id.toUpperCase()}`;
    return;
  }
  const selectedGpuBytes=estimateSurfaceGpuBytes(selected.resolution);
  // Reserve GPU residency before any KTX2 parsing or texture upload.
  // If the current scene cannot release enough memory, keep the fallback surface.
  const admission=surfaceGpuBudget.makeRoom(selected.body.id,selectedGpuBytes,(victimId)=>{
    if(victimId===focusedParentId)return false;
    const victim=planetVisuals.get(victimId)??satelliteVisuals.get(victimId);
    if(!victim)return false;
    const evicted=downgradePlanetTexture(victim.mesh,victimId,surfaceCache);
    if(evicted){
      upgradedSurfaceIds.delete(victimId);
      console.info(`[Astral] GPU LRU eviction: ${victimId}; estimated residency ${(currentSurfaceGpuBytes()/1048576).toFixed(1)} MiB / 768 MiB.`);
    }
    return evicted;
  });
  if(!admission.admitted){
    textureUpgradeStatus.textContent=`SURFACE WAITING FOR GPU MEMORY · ${selected.body.id.toUpperCase()}`;
    console.warn(`[Astral] Surface upgrade deferred: ${selected.body.id} needs ${(selectedGpuBytes/1048576).toFixed(1)} MiB; residency remains ${(currentSurfaceGpuBytes()/1048576).toFixed(1)} MiB / 768 MiB.`);
    return;
  }
  const cacheId=surfaceCacheKey(selected.body.id);
  const hasCachedSurface=surfaceCache.has(cacheId);
  const hasCachedKtx2=surfaceCache.hasKtx2(cacheId);
  const upgradeTask=surfaceStreamingTask.start(selected.body.id);
  if(!upgradeTask){
    textureUpgradeStatus.textContent=`SURFACE QUEUE BUSY · ${selected.body.id.toUpperCase()}`;
    return;
  }
  const upgradeSignal=upgradeTask.signal;
  foregroundRasterizationOwnerId=selected.body.parentId==="sun"?selected.body.id:selected.body.parentId;
  textureUpgradeStatus.textContent=`SURFACE: CHECKING CACHE · ${selected.resolution}PX · ${selected.body.id.toUpperCase()}`;
  console.info(`[Astral] Surface streaming task started: ${selected.body.id} · target ${selected.resolution}×${Math.floor(selected.resolution/2)} · visible radius ${selected.projectedRadius.toFixed(0)}px.`);
  let lastProgressPhase="";
  let lastProgressBucket=-1;
  const reportSurfaceProgress=(phase:string,completed:number,total:number,details?:{stage?:string;state?:string;durationMs?:number;tile?:number;tilesTotal?:number})=>{
    const percent=Math.max(0,Math.min(100,Math.round(completed/Math.max(1,total)*100)));
    const bucket=Math.floor(percent/5);
    const label=phase==="rasterize"?"RASTERIZING":phase==="package"?"PNG TILE PREPARATION":phase==="encode"?"BASIS ENCODING":"KTX2 TRANSCODE";
    if(phase==="encode"&&details?.stage&&details.state){
      const duration=details.durationMs===undefined?"":` · ${(details.durationMs/1000).toFixed(2)} s`;
      textureUpgradeStatus.textContent=`SURFACE ENCODING ${details.stage.toUpperCase()} · TILE ${details.tile}/${details.tilesTotal} · ${percent}%`;
      console.info(`[Astral] Surface ${selected.body.id} Basis ${details.stage} ${details.state}: tile ${details.tile}/${details.tilesTotal} · ${percent}%${duration}.`);
      return;
    }
    textureUpgradeStatus.textContent=`SURFACE ${label} · ${selected.body.id.toUpperCase()} · ${percent}% (${completed}/${total})`;
    if(phase!==lastProgressPhase||bucket!==lastProgressBucket){
      console.info(`[Astral] Surface ${selected.body.id} ${label.toLowerCase()}: ${percent}% (${completed}/${total}).`);
      lastProgressPhase=phase;lastProgressBucket=bucket;
    }
  };
  try{
    let restored=false;
    if(ktx2SurfaceRenderer){
      try{
        let cachedTiles=hasCachedKtx2
          ?await surfaceCache.restoreKtx2(surfaceCacheKey(selected.body.id),upgradeSignal)
          :await surfaceCache.restorePersistentKtx2(surfaceCacheKey(selected.body.id),upgradeSignal);
        if(cachedTiles){
          if(!hasCachedKtx2)surfaceCache.storeKtx2(surfaceCacheKey(selected.body.id),cachedTiles);
          const bumpScale=surfaceBumpScale(selected.body);
          await ktx2SurfaceRenderer.apply(selected.mesh,cachedTiles,bumpScale,upgradeSignal,(completed,total)=>reportSurfaceProgress("transcode",completed,total));
          monitorSurfaceFirstRender(selected.mesh,selected.body.id,selected.resolution);
          if(upgradeSignal.aborted)throw new DOMException("Surface generation aborted.","AbortError");
          restored=true;
          console.info(`[Astral] Persistent KTX2 surface restored: ${selected.body.id} · ${selected.resolution}px.`);
        }
      }catch(cacheRestoreError){
        if(upgradeSignal.aborted)throw cacheRestoreError;
        console.warn(`[Astral] KTX2 cache restore failed for ${selected.body.id}; regenerating surface.`,cacheRestoreError);
      }
    }
    if(!restored&&hasCachedSurface&&!hasCachedKtx2&&selected.resolution<=2048){
      restored=await restorePlanetTexture(selected.mesh,selected.body,surfaceCache,selected.resolution,upgradeSignal);
      if(upgradeSignal.aborted)throw new DOMException("Surface generation aborted.","AbortError");
    }else if(!restored&&hasCachedSurface&&selected.resolution>2048){
      console.info(`[Astral] Skipping legacy WebP cache for ${selected.body.id}; using tiled KTX2 path.`);
    }
    let upgraded=restored;
    let generatedKtx2=false;
    if(!upgraded&&ktx2SurfaceRenderer){
      try{
        let rasterized=await surfaceCache.restorePersistentRasterized(surfaceCacheKey(selected.body.id),upgradeSignal);
        if(rasterized&&rasterized.resolution!==selected.resolution){
          console.info(`[Astral] Discarding stale raster cache for ${selected.body.id}: ${rasterized.resolution}px != ${selected.resolution}px.`);
          rasterized=null;
        }
        if(rasterized){
          await surfaceCache.clearRasterCheckpoint(surfaceCacheKey(selected.body.id));
          console.info(`[Astral] Reusing persistent rasterized PNG tiles for ${selected.body.id} · ${rasterized.resolution}px; Basis encoding only.`);
        }else{
          throw new Error("Pre-game raster cache is missing for "+selected.body.id+". Return to the start screen and retry local surface preparation.");
        }
        if(upgradeSignal.aborted)throw new DOMException("Surface generation aborted.","AbortError");
        const tiles=await encodeRasterizedKtx2Surface(rasterized.tiles,upgradeSignal,progress=>reportSurfaceProgress(progress.phase,progress.completed,progress.total,progress));
        for(const tile of rasterized.tiles){tile.colorPng=new Uint8Array();tile.heightPng=new Uint8Array();}
        if(upgradeSignal.aborted)throw new DOMException("Surface generation aborted.","AbortError");
        const encodedBytes=tiles.reduce((sum,tile)=>sum+tile.color.byteLength+tile.heightMap.byteLength,0);
        console.info(`[Astral] Basis encoding complete: ${selected.body.id} · atlas ${selected.resolution}×${Math.floor(selected.resolution/2)} · ${tiles.length} KTX2 tiles · ${(encodedBytes/1048576).toFixed(2)} MiB compressed.`);
        // Commit the completed compressed payload to RAM and IndexedDB BEFORE
        // GPU transcode/upload. A navigation or renderer failure can no longer
        // destroy hours of procedural work; the next visit restores these bytes.
        const cachedInRam=surfaceCache.storeKtx2(surfaceCacheKey(selected.body.id),tiles);
        let cachedPersistently=false;
        try{
          cachedPersistently=await surfaceCache.persistKtx2(surfaceCacheKey(selected.body.id),tiles);
        }catch(cacheError){
          console.warn(`[Astral] Persistent KTX2 write failed for ${selected.body.id}; RAM cache retained.`,cacheError);
        }
        console.info(`[Astral] KTX2 cache committed before GPU upload: ${selected.body.id} · RAM ${cachedInRam?"stored":"skipped"} · IndexedDB ${cachedPersistently?"stored":"unavailable"} · compressed ${(surfaceCache.sizeBytes/1048576).toFixed(1)} MiB / 192 MiB`);
        const bumpScale=surfaceBumpScale(selected.body);
        await ktx2SurfaceRenderer.apply(selected.mesh,tiles,bumpScale,upgradeSignal,(completed,total)=>reportSurfaceProgress("transcode",completed,total));
        monitorSurfaceFirstRender(selected.mesh,selected.body.id,selected.resolution);
        if(upgradeSignal.aborted)throw new DOMException("Surface generation aborted.","AbortError");
        generatedKtx2=true;
        upgraded=true;
      }catch(ktx2Error){
        if(upgradeSignal.aborted)throw ktx2Error;
        console.warn(`[Astral] KTX2 surface path failed for ${selected.body.id}; using legacy texture path.`,ktx2Error);
      }
    }
    // Never rasterize a compatibility CanvasTexture in the live 3D scene.
    // If Basis fails, keep the 256px fallback and retry encoding from the durable
    // pre-game PNG cache on the next visit to this body.
    const activeResolution=upgraded?selected.resolution:256;
    if(!upgraded){
      textureUpgradeStatus.textContent="SURFACE ENCODING FAILED · "+selected.body.id.toUpperCase()+" · LOCAL RASTER RETAINED";
      console.warn("[Astral] High-resolution surface remains on its 256px fallback; pre-rasterized PNG cache is preserved for retry: "+selected.body.id+".");
    }
    if(upgraded){
      upgradedSurfaceIds.add(selected.body.id);
      surfaceLastEligibleAt.set(selected.body.id,now);
      // Account for the texture resolution actually installed. The admission estimate is based on the requested 4K/8K surface, while a legacy fallback is only 2K.
      surfaceGpuBudget.register(selected.body.id,estimateSurfaceGpuBytes(activeResolution));
      if(!restored&&!generatedKtx2&&!Array.isArray(selected.mesh.material)){
        const material=selected.mesh.material as THREE.MeshStandardMaterial;
        if(material.map&&material.bumpMap){
          try{
            const cached=await surfaceCache.store(surfaceCacheKey(selected.body.id),material.map,material.bumpMap);
            console.info(`[Astral] Compressed surface cache ${cached?"stored":"skipped"}: ${selected.body.id} · compressed ${(surfaceCache.sizeBytes/1048576).toFixed(1)} MiB / 192 MiB · decoded RAM ${(surfaceCache.decodedSizeBytes/1048576).toFixed(1)} MiB`);
          }catch(cacheError){
            console.warn(`[Astral] Could not compress surface cache for ${selected.body.id}; GPU surface remains active.`,cacheError);
          }
          // A camera/SOI cancellation can arrive while canvas.toBlob is pending.
          // Roll back in this task instead of waiting for the next frame's sweep.
          if(upgradeSignal.aborted)throw new DOMException("Surface generation aborted.","AbortError");
        }
      }else if(restored){
        console.info(`[Astral] Surface restored from compressed RAM cache: ${selected.body.id} · compressed ${(surfaceCache.sizeBytes/1048576).toFixed(1)} MiB · decoded RAM ${(surfaceCache.decodedSizeBytes/1048576).toFixed(1)} MiB`);
      }
      if(!firstRenderedSurfaceIds.has(selected.body.id))monitorSurfaceFirstRender(selected.mesh,selected.body.id,activeResolution);
      if(activeResolution>=selected.resolution&&!selected.mesh.userData.atmosphereShell){
        const atmosphere=createPlanetAtmosphere(selected.body);
        if(atmosphere){selected.mesh.add(atmosphere);selected.mesh.userData.atmosphereShell=atmosphere;updatePlanetAtmosphere(selected.mesh,sunMesh.position);console.info(`[Astral] Planetary atmosphere activated after ${activeResolution}px surface commit: ${selected.body.id}.`);}
      }
      textureUpgradeStatus.textContent=`SURFACE READY · ${activeResolution}PX · ${selected.body.id.toUpperCase()} · 100%`;
      console.info(`[Astral] Surface texture active at ${activeResolution}px: ${selected.body.id}`);
    }else{
      // Do not mark an unchanged fallback as upgraded: it must remain eligible
      // for a later retry instead of becoming permanently invisible to streaming.
      textureUpgradeStatus.textContent=`SURFACE UNCHANGED · ${selected.body.id.toUpperCase()}`;
    }
  }catch(error){
    if(upgradeSignal.aborted||(error instanceof DOMException&&error.name==="AbortError")){
      // Cancellation can arrive immediately after the renderer commits its GPU
      // materials. Roll that commit back before reporting the fallback as active.
      if(downgradePlanetTexture(selected.mesh,selected.body.id,surfaceCache)){
        console.info(`[Astral] Rolled back a late surface commit after cancellation: ${selected.body.id}.`);
      }
      upgradedSurfaceIds.delete(selected.body.id);
      surfaceGpuBudget.remove(selected.body.id);
      textureUpgradeStatus.textContent=`SURFACE CANCELED · ${selected.body.id.toUpperCase()}`;
      console.info(`[Astral] Surface work canceled cleanly: ${selected.body.id}; fallback texture retained.`);
    }else{
      // A failure after renderer commit must not leave an untracked GPU surface.
      if(downgradePlanetTexture(selected.mesh,selected.body.id,surfaceCache)){
        console.warn(`[Astral] Rolled back a failed surface commit: ${selected.body.id}.`);
      }
      upgradedSurfaceIds.delete(selected.body.id);
      surfaceGpuBudget.remove(selected.body.id);
      textureUpgradeStatus.textContent=`SURFACE ERROR · ${selected.body.id.toUpperCase()}`;
      console.error(`[Astral] ${selected.resolution}px surface generation failed for ${selected.body.id}`,error);
    }
  }finally{
    surfaceStreamingTask.finish(upgradeTask);
    foregroundRasterizationOwnerId=null;
  }
}
/** Rasterize one not-yet-prepared heliocentric planet at a time. No Basis workers or GPU uploads run here. */
function requestBackgroundSurfaceRasterization(now:number):void{
  const primaryBodies=allPlanets.filter(body=>body.parentId==="sun");
  const activePrimary=primaryBodies
    .map(body=>({body,soi:soiById.get(body.id),visual:planetVisuals.get(body.id)}))
    .filter(entry=>!!entry.soi&&!!entry.visual)
    .filter(entry=>camera.position.distanceTo(entry.visual!.mesh.position)*AU<=entry.soi!.soiRadiusM)
    .sort((a,b)=>a.soi!.soiRadiusM-b.soi!.soiRadiusM)[0]?.body.id??null;
  const activeForegroundTask=surfaceStreamingTask.activeTask;
  if(activeForegroundTask&&foregroundRasterizationOwnerId&&activePrimary!==foregroundRasterizationOwnerId){
    console.info(`[Astral] Freezing foreground surface ${activeForegroundTask.bodyId}: left owning primary SOI ${foregroundRasterizationOwnerId}.`);
    surfaceStreamingTask.cancel();
  }
  // A background job belongs to the primary planet whose Laplace sphere contained
  // the camera when it started. Leaving that sphere freezes the scanline checkpoint.
  if(backgroundRasterizationBusy&&backgroundRasterizationOwnerId&&activePrimary!==backgroundRasterizationOwnerId){
    console.info(`[Astral] Freezing background raster ${backgroundRasterizationBodyId??"queued planet"}: camera left owning primary SOI ${backgroundRasterizationOwnerId} (now ${activePrimary??"outside all primary SOIs"}).`);
    backgroundRasterizationController?.abort();
    return;
  }
  if(!activePrimary||!backgroundRasterizationStorageAvailable||backgroundRasterizationBusy||surfaceStreamingTask.isBusy||now-lastBackgroundRasterizationCheck<1000)return;
  lastBackgroundRasterizationCheck=now;
  const cameraToStarM=camera.position.distanceTo(sunMesh.position)*AU;
  if(cameraToStarM>STAR_SYSTEM_SURFACE_PREFETCH_RADIUS_M)return;
  const ordered=[...primaryBodies].sort((a,b)=>{
    if(a.id===activePrimary)return -1;if(b.id===activePrimary)return 1;
    const ap=planetVisuals.get(a.id)?.mesh.position??new THREE.Vector3();
    const bp=planetVisuals.get(b.id)?.mesh.position??new THREE.Vector3();
    return camera.position.distanceTo(ap)-camera.position.distanceTo(bp);
  });
  backgroundRasterizationBusy=true;
  const backgroundController=new AbortController();
  backgroundRasterizationController=backgroundController;
  backgroundRasterizationBodyId=ordered[0]?.id??null;
  backgroundRasterizationOwnerId=activePrimary;
  backgroundRasterizationTask=(async()=>{
    if(!await surfaceCache.isPersistentStorageAvailable()){
      backgroundRasterizationStorageAvailable=false;
      console.warn("[Astral] IndexedDB is unavailable; background raster prefetch disabled. Priority on-demand generation remains available.");
      return;
    }
    for(const body of ordered){
      if(backgroundController.signal.aborted)return;
      backgroundRasterizationBodyId=body.id;
      if(surfaceCache.hasKtx2(body.id)||await surfaceCache.hasPersistentKtx2(body.id))continue;
      if(backgroundController.signal.aborted)return;
      if(await surfaceCache.hasPersistentRasterized(body.id)){await surfaceCache.clearRasterCheckpoint(surfaceCacheKey(body.id));continue;}
      if(backgroundController.signal.aborted||surfaceStreamingTask.isBusy)return;
      const resolution=body.id==="earth"||body.id==="mars"?8192:4096;
      const controller=backgroundController;
      console.info(`[Astral] Star-system raster queue: ${body.id} · ${resolution}×${Math.floor(resolution/2)} · priority ${body.id===activePrimary?"CURRENT PLANET SOI":"background"} · Basis encoding deferred.`);
      let lastBucket=-1;
      try{
        const checkpoint=await surfaceCache.restoreRasterCheckpoint(surfaceCacheKey(body.id),resolution);
        if(checkpoint)console.info(`[Astral] Resuming frozen raster checkpoint: ${body.id} · row ${checkpoint.completedRows}/${checkpoint.totalRows}.`);
        const tiles=await rasterizeKtx2PlanetSurface(body,resolution,controller.signal,progress=>{
          if(progress.phase==="rasterize"){
            const percent=Math.round(progress.completed/Math.max(1,progress.total)*100);
            const bucket=Math.floor(percent/10);
            textureUpgradeStatus.textContent=`SYSTEM RASTER · ${body.id.toUpperCase()} · ${percent}%`;
            if(bucket!==lastBucket){lastBucket=bucket;console.info(`[Astral] Background raster ${body.id}: ${percent}% (${progress.completed}/${progress.total} rows).`);}
          }else if(progress.phase==="package"){
            textureUpgradeStatus.textContent=`SYSTEM PNG TILES · ${body.id.toUpperCase()} · ${progress.completed}/${progress.total}`;
            console.info(`[Astral] Background PNG tile preparation ${body.id}: ${progress.completed}/${progress.total}.`);
          }
        },12,checkpoint,async saved=>{const persisted=await surfaceCache.persistRasterCheckpoint(surfaceCacheKey(body.id),saved);console.info(`[Astral] Raster checkpoint ${persisted?"saved":"not saved"}: ${body.id} · ${saved.completedRows}/${saved.totalRows} rows in IndexedDB.`);});
        if(controller.signal.aborted)return;
        const bytes=tiles.reduce((sum,tile)=>sum+tile.colorPng.byteLength+tile.heightPng.byteLength,0);
        const persisted=await surfaceCache.persistRasterized(surfaceCacheKey(body.id),resolution,tiles);
        await surfaceCache.clearRasterCheckpoint(surfaceCacheKey(body.id));
        if(!persisted){
          backgroundRasterizationStorageAvailable=false;
          console.warn(`[Astral] Background raster for ${body.id} completed (${(bytes/1048576).toFixed(1)} MiB) but IndexedDB storage is unavailable or over quota; background prefetch disabled for this session and no Basis encoding was started.`);
          return;
        }
        console.info(`[Astral] Background raster cache committed: ${body.id} · ${resolution}px · four PNG tiles · ${(bytes/1048576).toFixed(1)} MiB. Waiting for entry into its own Laplace SOI before Basis encoding.`);
        return;
      }catch(error){
        if(controller.signal.aborted){console.info(`[Astral] Background raster paused for priority work: ${body.id}; incomplete tiles discarded.`);return;}
        console.error(`[Astral] Background raster failed for ${body.id}.`,error);
        return;
      }finally{
        if(backgroundRasterizationController===controller)backgroundRasterizationController=null;
      }
    }
  })().catch(error=>{
    console.error("[Astral] Background raster queue failed before a tile was committed.",error);
  }).finally(()=>{
    if(backgroundRasterizationController===backgroundController)backgroundRasterizationController=null;
    backgroundRasterizationBodyId=null;
    backgroundRasterizationOwnerId=null;
    backgroundRasterizationBusy=false;
    backgroundRasterizationTask=null;
  });
}
enterGameButton.addEventListener("click",()=>{void start();});
