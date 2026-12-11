import { AU, DAY, G, PLANETS, SUN, orbitalPeriodSeconds, orbitalPosition } from "./physics.js";

const canvas = document.querySelector("#solar-scene");
const status = document.querySelector("#scene-status");
const clock = document.querySelector("#clock");
const speedSelect = document.querySelector("#time-scale");
const menuWindow = document.querySelector("#menu-window");
const menuOpen = document.querySelector("#menu-open");
const menuClose = document.querySelector("#menu-close");
const dragHandle = document.querySelector("#menu-drag-handle");

const gl = canvas.getContext("webgl2", { antialias: true, alpha: false, powerPreference: "high-performance" });
if (!gl) {
  status.textContent = "ОШИБКА · WEBGL2 НЕ ПОДДЕРЖИВАЕТСЯ";
  throw new Error("Astral-1 requires WebGL2.");
}

const vertexSource = `#version 300 es
in vec3 aPosition;
in vec3 aNormal;
uniform mat4 uMvp;
uniform mat4 uModel;
out vec3 vNormal;
out float vFragDepth;
void main() {
  gl_Position = uMvp * vec4(aPosition, 1.0);
  vNormal = mat3(uModel) * aNormal;
  vFragDepth = 1.0 + gl_Position.w;
}`;
const fragmentSource = `#version 300 es
precision highp float;
in vec3 vNormal;
in float vFragDepth;
uniform float uLogDepthFC;
uniform vec3 uColor;
uniform vec3 uLightDirection;
uniform float uEmissive;
out vec4 outColor;
void main() {
  vec3 normal = normalize(vNormal);
  float diffuse = max(dot(normal, normalize(uLightDirection)), 0.0);
  float light = mix(0.16 + diffuse * 0.84, 1.0, uEmissive);
  vec3 color = uColor * light;
  gl_FragDepth = log2(vFragDepth) * uLogDepthFC;
  outColor = vec4(color, 1.0);
}`;
const program = createProgram(gl, vertexSource, fragmentSource);
const locations = {
  position: gl.getAttribLocation(program, "aPosition"),
  normal: gl.getAttribLocation(program, "aNormal"),
  mvp: gl.getUniformLocation(program, "uMvp"),
  model: gl.getUniformLocation(program, "uModel"),
  color: gl.getUniformLocation(program, "uColor"),
  light: gl.getUniformLocation(program, "uLightDirection"),
  emissive: gl.getUniformLocation(program, "uEmissive"),
  logDepth: gl.getUniformLocation(program, "uLogDepthFC")
};
const sphere = createSphere(gl, 28, 20);
const orbitBuffers = new Map();
const bodyVisuals = [
  { ...SUN, sceneRadius: SUN.radiusM / AU, scenePosition: [0,0,0], emissive: 1 },
  ...PLANETS.map((body) => ({
    ...body,
    sceneRadius: body.radiusM / AU,
    scenePosition: [0,0,0], emissive: 0
  }))
];
for (const body of PLANETS) orbitBuffers.set(body.id, createOrbit(gl, body));

let width = 1, height = 1;
let yaw = .72, pitch = 1.28, cameraDistance = 38;
let target = [0, 0, 0];
let focusId = null, focusOffset = [0, 0, 0], focusTransition = null;
let dragging = null;
let simulatedSeconds = 0, timeScale = Number(speedSelect.value);
let previousFrame = performance.now();

function resize() {
  const rect = canvas.getBoundingClientRect();
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  width = Math.max(1, Math.round(rect.width * dpr));
  height = Math.max(1, Math.round(rect.height * dpr));
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width; canvas.height = height;
    gl.viewport(0, 0, width, height);
  }
}
new ResizeObserver(resize).observe(canvas);
resize();

canvas.tabIndex = 0;
canvas.addEventListener("contextmenu", (event) => event.preventDefault());
canvas.addEventListener("pointerdown", (event) => {
  if (![0, 1, 2].includes(event.button)) return;
  event.preventDefault();
  canvas.focus({ preventScroll: true });
  dragging = { x: event.clientX, y: event.clientY, button: event.button, pointerId: event.pointerId, moved: false };
  canvas.setPointerCapture(event.pointerId);
});
canvas.addEventListener("pointermove", (event) => {
  if (!dragging || dragging.pointerId !== event.pointerId) return;
  const dx = event.clientX - dragging.x, dy = event.clientY - dragging.y;
  dragging.moved ||= Math.hypot(dx, dy) > 3;
  if (dragging.button === 2) {
    yaw -= dx * .006;
    pitch = Math.max(-1.48, Math.min(1.48, pitch + dy * .006));
  } else if (dragging.button === 1) {
    const scalePerPixel = 2 * cameraDistance * Math.tan(Math.PI / 6) / Math.max(1, canvas.clientHeight);
    const right = [Math.cos(yaw), 0, -Math.sin(yaw)];
    const up = [-Math.sin(yaw) * Math.sin(pitch), Math.cos(pitch), -Math.cos(yaw) * Math.sin(pitch)];
    const panTarget = focusId ? focusOffset : target;
    for (let axis = 0; axis < 3; axis++) panTarget[axis] += (-right[axis] * dx + up[axis] * dy) * scalePerPixel;
  }
  dragging.x = event.clientX; dragging.y = event.clientY;
});
function endCameraDrag(event) {
  if (!dragging || dragging.pointerId !== event.pointerId) return;
  if (!dragging.moved && dragging.button === 0) pickBody(event);
  dragging = null;
}
canvas.addEventListener("pointerup", endCameraDrag);
canvas.addEventListener("pointercancel", () => { dragging = null; });
canvas.addEventListener("lostpointercapture", () => { dragging = null; });
canvas.addEventListener("wheel", (event) => {
  event.preventDefault();
  const next = cameraDistance * Math.exp(event.deltaY * .001);
  const focused = focusId ? bodyVisuals.find((body) => body.id === focusId) : null;
  const minimum = focused ? focused.sceneRadius * 1.025 : 1e-8;
  if (Number.isFinite(next)) cameraDistance = Math.max(minimum, Math.min(1e4, next));
}, { passive: false });
canvas.addEventListener("keydown", (event) => { if (event.key === "Home") resetCamera(); });

speedSelect.addEventListener("change", () => { timeScale = Number(speedSelect.value); });
menuOpen.addEventListener("click", () => { menuWindow.hidden = false; menuOpen.classList.add("active"); });
menuClose.addEventListener("click", () => { menuWindow.hidden = true; menuOpen.classList.remove("active"); });
let windowDrag = null;
dragHandle.addEventListener("pointerdown", (event) => {
  if (event.target.closest("button")) return;
  const rect = menuWindow.getBoundingClientRect();
  windowDrag = { x: event.clientX - rect.left, y: event.clientY - rect.top };
  dragHandle.setPointerCapture(event.pointerId);
});
dragHandle.addEventListener("pointermove", (event) => {
  if (!windowDrag) return;
  const x = Math.max(68, Math.min(window.innerWidth - 120, event.clientX - windowDrag.x));
  const y = Math.max(68, Math.min(window.innerHeight - 60, event.clientY - windowDrag.y));
  menuWindow.style.left = `${x}px`; menuWindow.style.top = `${y}px`;
});
dragHandle.addEventListener("pointerup", () => { windowDrag = null; });
dragHandle.addEventListener("pointercancel", () => { windowDrag = null; });

gl.enable(gl.DEPTH_TEST);
gl.depthFunc(gl.LEQUAL);
gl.clearColor(.018, .029, .052, 1);
status.innerHTML = '<span class="status-dot"></span> WEBGL2 · СЦЕНА ГОТОВА';

function frame(now) {
  const delta = Math.min(.1, (now - previousFrame) / 1000);
  previousFrame = now;
  simulatedSeconds += delta * timeScale;
  updateCameraFocus();
  resize();
  drawScene();
  updateClock();
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);

function drawScene() {
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.useProgram(program);
  const aspect = width / height;
  const far = Math.max(100, cameraDistance * 4 + 40);
  const near = Math.max(1e-12, Math.min(1e-5, cameraDistance * .0001));
  const projection = perspective(60 * Math.PI / 180, aspect, near, far);
  gl.uniform1f(locations.logDepth, 1 / Math.log2(far + 1));
  const cp = Math.cos(pitch);
  const eye = [
    target[0] + cameraDistance * cp * Math.sin(yaw),
    target[1] + cameraDistance * Math.sin(pitch),
    target[2] + cameraDistance * cp * Math.cos(yaw)
  ];
  const view = lookAt(eye, target, [0,1,0]);
  for (const body of PLANETS) {
    const path = orbitBuffers.get(body.id);
    const identity = identity4();
    gl.uniformMatrix4fv(locations.model, false, identity);
    gl.uniformMatrix4fv(locations.mvp, false, multiply4(multiply4(projection, view), identity));
    gl.uniform3f(locations.color, .16, .25, .39);
    gl.uniform1f(locations.emissive, .0);
    gl.bindBuffer(gl.ARRAY_BUFFER, path);
    gl.enableVertexAttribArray(locations.position);
    gl.vertexAttribPointer(locations.position, 3, gl.FLOAT, false, 0, 0);
    gl.disableVertexAttribArray(locations.normal);
    gl.vertexAttrib3f(locations.normal, 0, 1, 0);
    gl.drawArrays(gl.LINE_STRIP, 0, path.count);
  }

  for (const body of bodyVisuals) {
    const position = body.id === "sun" ? [0,0,0] : orbitalPosition(body, simulatedSeconds).map(v => v / AU);
    body.scenePosition = position;
    const rotation = rotationY(simulatedSeconds / (body.rotationSeconds || DAY) * Math.PI * 2);
    const axialTilt = rotationX(body.axialTiltRad || 0);
    const model = multiply4(translation(position[0], position[1], position[2]), multiply4(axialTilt, multiply4(rotation, scaling(body.sceneRadius, body.sceneRadius, body.sceneRadius))));
    const mvp = multiply4(multiply4(projection, view), model);
    gl.uniformMatrix4fv(locations.model, false, model);
    gl.uniformMatrix4fv(locations.mvp, false, mvp);
    const lightLength = Math.hypot(position[0], position[1], position[2]) || 1;
    const lightDirection = body.id === "sun" ? [.35, .42, .84] : [-position[0] / lightLength, -position[1] / lightLength, -position[2] / lightLength];
    gl.uniform3fv(locations.light, lightDirection);
    gl.uniform3fv(locations.color, body.color);
    gl.uniform1f(locations.emissive, body.emissive);
    gl.bindBuffer(gl.ARRAY_BUFFER, sphere.vertices);
    gl.enableVertexAttribArray(locations.position);
    gl.vertexAttribPointer(locations.position, 3, gl.FLOAT, false, 24, 0);
    gl.enableVertexAttribArray(locations.normal);
    gl.vertexAttribPointer(locations.normal, 3, gl.FLOAT, false, 24, 12);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, sphere.indices);
    gl.drawElements(gl.TRIANGLES, sphere.indexCount, gl.UNSIGNED_INT, 0);
  }
}

function updateCameraFocus() {
  if (focusId) {
    const body = PLANETS.find((item) => item.id === focusId);
    if (body) {
      const p = orbitalPosition(body, simulatedSeconds).map((v) => v / AU);
      target = p.map((v, i) => v + focusOffset[i]);
    }
  }
  if (focusTransition) {
    const t = Math.min(1, (performance.now() - focusTransition.started) / focusTransition.duration);
    const eased = t * t * (3 - 2 * t);
    cameraDistance = focusTransition.from + (focusTransition.to - focusTransition.from) * eased;
    if (t >= 1) focusTransition = null;
  }
}
function focusOnBody(id) {
  const body = PLANETS.find((item) => item.id === id);
  if (!body) return;
  focusId = id; focusOffset = [0, 0, 0];
  const nextDistance = Math.max(body.radiusM / AU * 3.5, 1e-10);
  focusTransition = { from: cameraDistance, to: nextDistance, started: performance.now(), duration: 720 };
}
function resetCamera() {
  yaw = .72; pitch = 1.28; cameraDistance = 38;
  target = [0, 0, 0]; focusOffset = [0, 0, 0]; focusId = null; focusTransition = null;
}
function pickBody(event) {
  const rect = canvas.getBoundingClientRect(), far = Math.max(100, cameraDistance * 4 + 40);
  const near = Math.max(1e-12, Math.min(1e-5, cameraDistance * .0001));
  const projection = perspective(60 * Math.PI / 180, width / height, near, far);
  const cp = Math.cos(pitch);
  const eye = [target[0] + cameraDistance * cp * Math.sin(yaw), target[1] + cameraDistance * Math.sin(pitch), target[2] + cameraDistance * cp * Math.cos(yaw)];
  const vp = multiply4(projection, lookAt(eye, target, [0,1,0]));
  let best = null, bestScore = Infinity;
  for (const body of PLANETS) {
    const p = orbitalPosition(body, simulatedSeconds).map((v) => v / AU);
    const x = vp[0]*p[0]+vp[4]*p[1]+vp[8]*p[2]+vp[12];
    const y = vp[1]*p[0]+vp[5]*p[1]+vp[9]*p[2]+vp[13];
    const w = vp[3]*p[0]+vp[7]*p[1]+vp[11]*p[2]+vp[15];
    if (w <= 0) continue;
    const sx = (x/w*.5+.5)*rect.width, sy = (1-(y/w*.5+.5))*rect.height;
    const distance = Math.hypot(event.clientX-rect.left-sx,event.clientY-rect.top-sy);
    const projectedRadius = body.radiusM/AU*rect.height/(2*Math.tan(Math.PI/6)*w);
    const score = distance/Math.max(12,projectedRadius*1.2);
    if (distance <= 16 && score < bestScore) { best = body.id; bestScore = score; }
  }
  if (best) focusOnBody(best);
}

function createOrbit(context, body) {
  const vertices = [];
  for (let i = 0; i <= 256; i++) {
    const anomaly = i / 256 * Math.PI * 2;
    const clone = { ...body, meanAnomalyRad: anomaly };
    const p = orbitalPosition(clone, 0);
    vertices.push(p[0] / AU, p[1] / AU, p[2] / AU);
  }
  const buffer = context.createBuffer();
  context.bindBuffer(context.ARRAY_BUFFER, buffer);
  context.bufferData(context.ARRAY_BUFFER, new Float32Array(vertices), context.STATIC_DRAW);
  buffer.count = vertices.length / 3;
  return buffer;
}

function createSphere(context, longitudeSegments, latitudeSegments) {
  const vertices = [], indices = [];
  for (let lat = 0; lat <= latitudeSegments; lat++) {
    const theta = lat * Math.PI / latitudeSegments;
    for (let lon = 0; lon <= longitudeSegments; lon++) {
      const phi = lon * Math.PI * 2 / longitudeSegments;
      const x = Math.sin(theta) * Math.cos(phi), y = Math.cos(theta), z = Math.sin(theta) * Math.sin(phi);
      vertices.push(x,y,z,x,y,z);
    }
  }
  for (let lat = 0; lat < latitudeSegments; lat++) {
    for (let lon = 0; lon < longitudeSegments; lon++) {
      const a = lat * (longitudeSegments + 1) + lon, b = a + longitudeSegments + 1;
      indices.push(a,b,a+1,b,b+1,a+1);
    }
  }
  const vertexBuffer = context.createBuffer();
  context.bindBuffer(context.ARRAY_BUFFER, vertexBuffer);
  context.bufferData(context.ARRAY_BUFFER, new Float32Array(vertices), context.STATIC_DRAW);
  const indexBuffer = context.createBuffer();
  context.bindBuffer(context.ELEMENT_ARRAY_BUFFER, indexBuffer);
  context.bufferData(context.ELEMENT_ARRAY_BUFFER, new Uint32Array(indices), context.STATIC_DRAW);
  return { vertices: vertexBuffer, indices: indexBuffer, indexCount: indices.length };
}

function createProgram(context, vertexText, fragmentText) {
  const compile = (type, source) => {
    const shader = context.createShader(type);
    context.shaderSource(shader, source); context.compileShader(shader);
    if (!context.getShaderParameter(shader, context.COMPILE_STATUS)) throw new Error(context.getShaderInfoLog(shader));
    return shader;
  };
  const p = context.createProgram();
  context.attachShader(p, compile(context.VERTEX_SHADER, vertexText));
  context.attachShader(p, compile(context.FRAGMENT_SHADER, fragmentText));
  context.linkProgram(p);
  if (!context.getProgramParameter(p, context.LINK_STATUS)) throw new Error(context.getProgramInfoLog(p));
  return p;
}

function identity4() { return new Float32Array([1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]); }
function translation(x,y,z) { const m=identity4(); m[12]=x; m[13]=y; m[14]=z; return m; }
function scaling(x,y,z) { const m=identity4(); m[0]=x; m[5]=y; m[10]=z; return m; }
function rotationY(a) { const c=Math.cos(a),s=Math.sin(a); return new Float32Array([c,0,-s,0, 0,1,0,0, s,0,c,0, 0,0,0,1]); }
function rotationX(a) { const c=Math.cos(a),s=Math.sin(a); return new Float32Array([1,0,0,0, 0,c,s,0, 0,-s,c,0, 0,0,0,1]); }
function multiply4(a,b) {
  const out=new Float32Array(16);
  for(let c=0;c<4;c++) for(let r=0;r<4;r++) out[c*4+r]=a[r]*b[c*4]+a[4+r]*b[c*4+1]+a[8+r]*b[c*4+2]+a[12+r]*b[c*4+3];
  return out;
}
function perspective(fov,aspect,near,far) {
  const f=1/Math.tan(fov/2),nf=1/(near-far),m=new Float32Array(16);
  m[0]=f/aspect;m[5]=f;m[10]=(far+near)*nf;m[11]=-1;m[14]=2*far*near*nf;return m;
}
function lookAt(eye,center,up) {
  const sub=(a,b)=>a.map((v,i)=>v-b[i]), norm=(v)=>{const l=Math.hypot(...v)||1;return v.map(x=>x/l);};
  const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
  const z=norm(sub(eye,center)),x=norm(cross(up,z)),y=cross(z,x);
  return new Float32Array([x[0],y[0],z[0],0,x[1],y[1],z[1],0,x[2],y[2],z[2],0,-x.reduce((s,v,i)=>s+v*eye[i],0),-y.reduce((s,v,i)=>s+v*eye[i],0),-z.reduce((s,v,i)=>s+v*eye[i],0),1]);
}
function updateClock() {
  const date = new Date(Date.UTC(2000,0,1,12,0,0) + simulatedSeconds * 1000);
  clock.textContent = date.toISOString().replace("T"," ").slice(0,19) + " UTC";
}
