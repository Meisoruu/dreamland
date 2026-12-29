// Discrete flow rules follow Minecraft 26.2 FlowingFluid/WaterFluid; queued work stays bounded to loaded chunks.
import { HOME, variant } from '../game/js/home-models.js';
import { F } from '../game/js/farm-data.js';
import { AIR, BEDROCK, WATER, WATER_FALLING, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, SOLID, isWater, isWaterFlow, isWaterSource, waterLevel, flowingWater } from '../game/js/blocks.js';
import { FEATURES, HEIGHT, WORLD_LIMIT } from '../game/js/config.js';
const SIDES=[[1,0],[-1,0],[0,1],[0,-1]];
const key=(x,y,z)=>`${x},${y},${z}`;
export const waterContainer=id=>!!HOME[id]?.wet||id===CAMPFIRE_WET;
export const waterReplaceable=id=>id===AIR||isWater(id)||id===CAMPFIRE||id===CAMPFIRE_LIT||!!HOME[id]?.torch||!!F[id]?.plant;
const source=id=>isWaterSource(id)||waterContainer(id);
const wet=id=>isWater(id)||waterContainer(id);
function openFace(a,b,dy=0) {
 const x=HOME[a],y=HOME[b];
 if(dy<0 && ((x?.slab&&!x.up)||(y?.slab&&y.up)))return false;
 if(dy>0 && ((x?.slab&&x.up)||(y?.slab&&!y.up)))return false;
 return dy!==0||!x?.slab||!y?.slab||x.up===y.up;
}
export class WaterSimulator {
 constructor(world,{config=FEATURES.water,onBatch=()=>{}}={}) {
  this.world=world;this.config={...FEATURES.water,...config};this.onBatch=onBatch;
  this.queue=[];this.head=0;this.queued=new Set();this.accum=0;
 }
 get pending(){return this.queue.length-this.head}
 #loaded(x,z){return this.world.isChunkLoaded?this.world.isChunkLoaded(x>>4,z>>4):true}
 #get(x,y,z){
  if(y<0)return BEDROCK;if(y>=HEIGHT)return AIR;
  if(!this.#loaded(x,z))return undefined;
  return this.world.getLoaded?this.world.getLoaded(x,y,z):this.world.get(x,y,z)
 }
 #enqueue(x,y,z){
  if(y<1||y>=HEIGHT||Math.abs(x)>WORLD_LIMIT||Math.abs(z)>WORLD_LIMIT||!this.#loaded(x,z))return;
  const k=key(x,y,z);if(this.queued.has(k))return;this.queued.add(k);this.queue.push([x,y,z])
 }
 #around(x,y,z){
  this.#enqueue(x,y,z);this.#enqueue(x,y-1,z);this.#enqueue(x,y+1,z);
  for(const [dx,dz] of SIDES)this.#enqueue(x+dx,y,z+dz)
 }
 onBlockChange(x,y,z,before,after){
  if(wet(before)||wet(after)){this.#around(x,y,z);return}
  if(wet(this.#get(x,y+1,z))||wet(this.#get(x,y-1,z))||SIDES.some(([dx,dz])=>wet(this.#get(x+dx,y,z+dz))))this.#around(x,y,z);
 }
 onChunkLoaded(cx,cz,data=this.world.chunk(cx,cz)){
  data=data.slice();const mods=this.world.chunkMods?.(cx,cz)??[];
  for(let i=0;i<mods.length;i+=2)data[mods[i]]=mods[i+1];
  for(let i=0;i<data.length;i++){
   const x=cx*16+(i&15),y=i>>8,z=cz*16+((i>>4)&15);
   if(isWaterFlow(data[i])||waterContainer(data[i]))this.#around(x,y,z);
   if((i&15)===0&&wet(this.#get(x-1,y,z)))this.#enqueue(x-1,y,z);
   if((i&15)===15&&wet(this.#get(x+1,y,z)))this.#enqueue(x+1,y,z);
   if(((i>>4)&15)===0&&wet(this.#get(x,y,z-1)))this.#enqueue(x,y,z-1);
   if(((i>>4)&15)===15&&wet(this.#get(x,y,z+1)))this.#enqueue(x,y,z+1);
  }
 }
 tick(dt){
  this.accum+=Math.max(0,dt)*1000;let n=0;
  while(this.accum>=this.config.tickMs&&n++<this.config.maxCatchupSteps){this.accum-=this.config.tickMs;this.step()}
  if(n>this.config.maxCatchupSteps)this.accum=Math.min(this.accum,this.config.tickMs)
 }
 #canEnter(a,b,dy=0){return b!==undefined&&(waterReplaceable(b)||HOME[b]?.slab)&&openFace(a,b,dy)}
 #hole(x,y,z,b){return y>1&&this.#canEnter(b,this.#get(x,y-1,z),-1)}
 // FlowingFluid#getNewLiquid: convert between two sources, use falling level, then decay by one per horizontal cell.
 #desired(x,y,z,b){
  const below=this.#get(x,y-1,z);let count=0,best=8;
  for(const [dx,dz] of SIDES){
   const n=this.#get(x+dx,y,z+dz);
   if(!wet(n)||!openFace(b,n))continue;
   if(source(n))count++;
   best=Math.min(best,(source(n)||n===WATER_FALLING?0:waterLevel(n))+1);
  }
  if(this.config.infiniteSources&&count>=2&&(source(below)||(SOLID[below]&&!HOME[below]?.slab)))return WATER;
  const above=this.#get(x,y+1,z);
  if(wet(above)&&openFace(above,b,-1))return WATER_FALLING;
  return best<=this.config.maxLevel?flowingWater(best):AIR;
 }
 // FlowingFluid#getSlopeDistance searches at most four horizontal steps and keeps every shortest route to a hole.
 #distance(x,y,z,ox,oz){
  const todo=[[x,z,0]],seen=new Set([ox+','+oz,x+','+z]);
  for(let i=0;i<todo.length;i++){
   const [a,c,d]=todo[i],b=this.#get(a,y,c);
   if(this.#hole(a,y,c,b))return d;
   if(d===4)continue;
   for(const [dx,dz] of SIDES){
    const X=a+dx,Z=c+dz,k=X+','+Z,n=this.#get(X,y,Z);
    if(seen.has(k)||source(n)||!this.#canEnter(b,n))continue;
    seen.add(k);todo.push([X,Z,d+1])
   }
  }
  return Infinity
 }
 // FlowingFluid#spread: try the downward cell first; after a successful drop, also spread sideways only with >=3 source neighbours.
 step(){
  const changes=[],end=Math.min(this.queue.length,this.head+this.config.perTick);
  const tasks=this.queue.slice(this.head,end).map(p=>[...p,wet(this.#get(...p))]);this.head=end;
  for(const [x,y,z] of tasks)this.queued.delete(key(x,y,z));
  const write=(x,y,z,id)=>{
   const old=this.#get(x,y,z);if(old===id||old===undefined)return false;
   if(!this.world.set(x,y,z,id,{simulation:true}))return false;
   changes.push([x,y,z,id]);this.#around(x,y,z);return true
  };
  for(const [x,y,z,active] of tasks){
   if(!active)continue;
   let b=this.#get(x,y,z);if(!wet(b))continue;
   if(!source(b)){const n=this.#desired(x,y,z,b);if(n!==b){write(x,y,z,n);b=this.#get(x,y,z)}}
   if(!wet(b))continue;
   const below=this.#get(x,y-1,z),down=this.#canEnter(b,below,-1);
   const put=(X,Y,Z,n)=>{
    const target=this.#get(X,Y,Z),slab=HOME[target];
    if(slab?.slab&&!slab.wet)return write(X,Y,Z,variant(slab.item,slab.d,slab.up+2));
    if(target===CAMPFIRE||target===CAMPFIRE_LIT)return write(X,Y,Z,CAMPFIRE_WET);
    if(source(target))return false;
    if(waterReplaceable(target))return write(X,Y,Z,n);
    return false
   };
   // WaterFluid.canBeReplacedWith only accepts non-water when flowing DOWN.
   // Existing flowing water is a water hole for slope search, but is not overwritten.
   if(y>1&&down&&!wet(below)){
    put(x,y-1,z,this.#desired(x,y-1,z,below));
    if(SIDES.filter(([dx,dz])=>source(this.#get(x+dx,y,z+dz))).length<3)continue;
   }else if(!source(b)&&this.#hole(x,y,z,b))continue;
   const level=(source(b)||b===WATER_FALLING?0:waterLevel(b))+1;
   if(level>this.config.maxLevel)continue;
   let best=Infinity;const choices=[];
   for(const [dx,dz] of SIDES){
    const X=x+dx,Z=z+dz,n=this.#get(X,y,Z);
    if(source(n)||!this.#canEnter(b,n))continue;
    const distance=this.#distance(X,y,Z,x,z);best=Math.min(best,distance);choices.push([X,Z,distance])
   }
   for(const [X,Z,d] of choices)if(d===best){
    if(!wet(this.#get(X,y,Z)))put(X,y,Z,flowingWater(level));
   }
  }
  if(this.head===this.queue.length){this.queue=[];this.head=0}
  else if(this.head>this.config.perTick*2){this.queue=this.queue.slice(this.head);this.head=0}
  if(changes.length)this.onBatch(changes);
  return {processed:tasks.length,remaining:this.pending,changes}
 }
}
