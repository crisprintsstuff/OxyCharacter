// Compare an editable GLB to independent static exports before and after editing.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Vector3 } from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

const [editable, baked, target, neutral, changed, value] = process.argv.slice(2);
assert(value, 'usage: node gnm.mjs editable.glb baked.glb target rest.glb changed.glb weight');

async function meshes(path) {
  const bytes = readFileSync(path);
  const { scene } = await new GLTFLoader().parseAsync(
    bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.length), '');
  scene.updateMatrixWorld(true);
  const parts = [];
  scene.traverse(obj => { if (obj.isMesh) parts.push(obj); });
  assert(parts.length > 0);
  return { scene, parts };
}

const { scene, parts } = await meshes(editable);
const rig = parts[0].skeleton;
if (rig) assert.equal(rig.bones.length, 64);
for (const mesh of parts) {
  assert.equal(mesh.skeleton, rig);
  assert.deepEqual(mesh.morphTargetDictionary, parts[0].morphTargetDictionary);
  assert.deepEqual(mesh.morphTargetInfluences, parts[0].morphTargetInfluences);
  assert(Object.hasOwn(mesh.morphTargetDictionary, target));
}

async function compare(path) {
  const reference = (await meshes(path)).parts;
  assert.equal(reference.length, parts.length);
  scene.updateMatrixWorld(true);
  const a = new Vector3(), b = new Vector3();
  let max = 0, vertices = 0;
  for (const [i, mesh] of parts.entries()) {
    const ref = reference[i];
    assert.equal(mesh.name, ref.name);
    assert(!ref.skeleton && !ref.morphTargetInfluences);
    const n = mesh.geometry.attributes.position.count;
    assert.equal(n, ref.geometry.attributes.position.count);
    for (let v = 0; v < n; v++) {
      mesh.getVertexPosition(v, a);
      ref.getVertexPosition(v, b);
      max = Math.max(max, a.distanceTo(b));
    }
    vertices += n;
  }
  console.log(path, vertices, 'vertices, max error', max, 'm');
  assert(max < 1e-5);
}

await compare(baked);
rig?.pose();
for (const mesh of parts) mesh.morphTargetInfluences.fill(0);
await compare(neutral);
for (const mesh of parts) mesh.morphTargetInfluences[mesh.morphTargetDictionary[target]] = Number(value);
await compare(changed);
