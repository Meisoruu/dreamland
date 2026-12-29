import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Player } from '../game/js/player.js';
import { Generator } from '../game/js/worldgen.js';
import { AIR, WATER, STONE, BEDROCK, C, liquidHeight } from '../game/js/blocks.js';
import { variant } from '../game/js/home-models.js';
import { createInventory } from '../game/js/inventory.js';
import { craftAtStation } from '../game/js/stations.js';
import { dropsFor, breakTime } from '../game/js/items.js';
import { localGame } from './local-server-helper.mjs';
import { isLanHost } from '../game/js/protocol.js';
import { Bot, startServer } from './helpers.mjs';

test('LAN keeps the paused host session, inventory and location and accepts a guest', async t=>{
  const {server, net, messages}=await localGame(t,{timing:{idle:60000}});
  const host=server.localSession;
  host.inv.slots[0]={id:'iron_ingot',n:4};
  net.send({type:'pause',on:true});
  await messages.wait('paused');
  const {x,y,z}=host;
  const port=await server.openLan();
  assert.equal(server.paused,false);
  assert.equal(await server.openLan(),port);
  const guest=await Bot.connect(port);
  const hello=await guest.hello({nick:'Guest'});
  assert.equal(hello.type,'welcome');
  assert.equal(hello.host,false);
  assert.equal(hello.players[0].item,'iron_ingot');
  assert.equal(server.localSession,host);
  assert.deepEqual([host.x,host.y,host.z],[x,y,z]);
  assert.equal(host.inv.slots[0].n,4);
  const other=await Bot.connect(port);
  assert.equal((await other.hello({nick:host.nick})).type,'error');
  guest.ws.close();
  assert.equal(isLanHost('8.8.8.8'),false);
  assert.equal(isLanHost('192.168.1.12'),true);
});

test('swimming stays immersed at low and high frame rates, then dives', () => {
  for (const fps of [20, 60, 144]) {
    const p = new Player({getBlock: (x,y) => y <= 10 ? WATER : AIR});
    p.pos.set(.5, 6, .5);
    const surface = 10 + liquidHeight(WATER);
    const heights = [];
    for (let i=0;i<fps*6;i++) {
      p.update(1/fps,{forward:0,strafe:0,jump:true});
      assert.ok(p.inWater);
      if (i > fps*3) {
        assert.ok(Math.abs(p.vel.y)<.35);
        assert.ok(p.pos.y+1.5>surface && p.pos.y+.65<surface);
        heights.push(p.pos.y);
      }
    }
    assert.ok(Math.max(...heights)-Math.min(...heights)>.06);
    for(let i=0;i<fps;i++) p.update(1/fps,{forward:0,strafe:0});
    assert.ok(p.pos.y+1.6<surface);
  }
});

test('walking parallel to a door and a bed does not snag', () => {
  for(const [name,z] of [['door',.44],['bed',-.301]]) {
    const p=new Player({getBlock:(x,y,bz)=>y===9?STONE:x===0&&y===10&&bz===0?variant(name):AIR});
    p.pos.set(-1,10,z);
    for(let i=0;i<60;i++)p.update(1/60,{forward:0,strafe:1});
    assert.ok(p.pos.x>1.5 && Math.abs(p.pos.y-10)<.001);
  }
});

test('deep seed preserves surface altitude, has bedrock at -60 and iron below zero', () => {
  const g = new Generator(73,true,3), old = new Generator(73,true,2);
  assert.equal(g.column(0,0).h-60,old.column(0,0).h);
  const {data} = g.generateChunk(0,0);
  assert.ok(data.slice(0,256).every(id=>id===BEDROCK));
  assert.ok(data.slice(256,60*256).includes(C.iron_ore));
  assert.deepEqual(data,new Generator(73,true,3).generateChunk(0,0).data);
});

test('mined iron becomes a faster pickaxe through furnace and workbench', async t => {
  const {server}=await localGame(t);
  const inv=createInventory();
  inv.slots[0]={...dropsFor(C.iron_ore,'stone_pickaxe')[0],n:3};
  inv.slots[1]={id:'coal',n:3};
  inv.slots[2]={id:'stick',n:2};
  const slots=[inv.slots[0],inv.slots[1],null];
  server.homes.boxes.set('0,45,0',slots);
  for(let i=0;i<3;i++)server.farm.kitchen(8);
  assert.equal(slots[2].id,'iron_ingot');
  assert.equal(slots[2].n,3);
  inv.slots[0]=slots[2];
  server.homes.boxes.delete('0,45,0');
  assert.ok(craftAtStation(inv,'workbench','iron_pickaxe'));
  assert.ok(inv.slots.some(s=>s?.id==='iron_pickaxe'));
  assert.ok(breakTime(STONE,'iron_pickaxe')<breakTime(STONE,'stone_pickaxe'));
});

test('an observer sees the server inventory, strikes and empty hands without movement', async t=>{
  const s=await startServer();
  t.after(()=>s.stop());
  const a=await s.join('Actor'), b=await s.join('Viewer');
  s.session(a).inv.slots[2]={id:'iron_axe',n:1};
  a.send({type:'move',...a.welcome.pos,yaw:1,pitch:.5,slot:2});
  await b.waitFor('equip',m=>m.id===a.id&&m.item==='iron_axe');
  a.send({type:'swing',slot:2,item:'gold_ore'});
  assert.equal((await b.waitFor('gesture')).item,'iron_axe');
  b.clearInbox();
  s.session(a).inv.slots[2]=null;
  await b.waitFor('equip',m=>m.id===a.id&&m.item===null);
});
