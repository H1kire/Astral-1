import * as THREE from "three";
import { CSS2DObject } from "three/addons/renderers/CSS2DRenderer.js";

export function createBodyLabel(name: string, kind = "label-body"): CSS2DObject {
  const element = document.createElement("div");
  element.className = `body-label ${kind}`;
  element.textContent = name;
  return new CSS2DObject(element);
}

export function createOrbitLine(color: number): THREE.Line {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.Float32BufferAttribute(new Float32Array(257 * 3), 3));
  const material = new THREE.LineBasicMaterial({
    color,
    transparent: true,
    opacity: 0.28,
    depthWrite: false,
  });
  return new THREE.Line(geometry, material);
}
