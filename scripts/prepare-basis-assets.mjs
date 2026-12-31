import { copyFileSync, mkdirSync } from "node:fs";
import { resolve } from "node:path";

const source = resolve("node_modules/three/examples/jsm/libs/basis");
const destination = resolve("public/basis");
mkdirSync(destination, { recursive: true });
for (const file of ["basis_transcoder.js", "basis_transcoder.wasm"]) {
  copyFileSync(resolve(source, file), resolve(destination, file));
}
console.info("[Astral] Three.js Basis transcoder assets prepared in public/basis.");
