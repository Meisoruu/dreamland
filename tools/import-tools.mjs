import fs from 'node:fs';
import path from 'node:path';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';

globalThis.ProgressEvent ??= class extends Event {};
// node tools/import-tools.mjs <directory containing Kubomir_Stone_Axe etc.>
const out = 'game/models';
fs.mkdirSync(out, {recursive:true});
for (const name of ['Stone_Axe','Stone_Pickaxe','Stone_Shovel','Stone_Sword','Iron_Hoe']) {
  const src = path.join(process.argv[2], 'Kubomir_'+name, name);
  const glb = fs.readFileSync(src+'.glb');
  const end = 20 + glb.readUInt32LE(12);
  const doc = JSON.parse(glb.toString('utf8',20,end));
  // All parts share one pixel atlas. Keep its PNG outside the geometry for the browser.
  const view = doc.bufferViews[doc.images[0].bufferView];
  const start = end + 8 + (view.byteOffset || 0);
  const dest = path.join(out,name.toLowerCase());
  fs.writeFileSync(dest+'.png',glb.subarray(start,start+view.byteLength));
  doc.materials = [{}];
  doc.buffers[0].uri = 'data:application/octet-stream;base64,'+glb.subarray(end+8).toString('base64');
  const {scene} = await new GLTFLoader().parseAsync(JSON.stringify(doc),'');
  scene.updateMatrixWorld();
  const parts = [];
  scene.traverse(o => {
    if (o.isMesh) parts.push(o.geometry.clone().applyMatrix4(o.matrixWorld));
  });
  const geo = mergeGeometries(parts);
  const data = geo.toJSON().data;
  fs.writeFileSync(dest+'.json',JSON.stringify({data},(_,v)=>typeof v==='number'?Math.round(v*1e6)/1e6:v));
}
