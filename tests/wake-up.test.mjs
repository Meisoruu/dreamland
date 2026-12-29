import test from 'node:test';
import assert from 'node:assert/strict';
import { WAKE_TIME, WakeUp, wakePose, wakeSight } from '../game/js/wake-up.js';
import { SoundSystem } from '../game/js/sounds.js';
import { STONE } from '../game/js/blocks.js';

test('пробуждение: лежит лицом в небо и встаёт плавно, зрение возвращается через две секунды', () => {
  const lying = wakePose(0), up = wakePose(WAKE_TIME);
  assert.ok(lying.height < 0.2 && lying.pitch > 1.1 && lying.back > 0.7);
  assert.deepEqual(up, { height: 1, back: 0, pitch: 0, roll: 0 });
  let last = lying;
  for (let t = 0; t <= WAKE_TIME; t += 1 / 60) {
    const p = wakePose(t);
    assert.ok(p.height >= last.height - 1e-9 && p.back <= last.back + 1e-9, 'не проваливается обратно');
    assert.ok(Math.abs(p.height - last.height) < 0.03 && Math.abs(p.pitch - last.pitch) < 0.05, `рывок в ${t}`);
    last = p;
  }
  assert.equal(wakeSight(0).lids, 0);
  const open = wakeSight(1.2); // глаза открыты — ярко и мутно
  assert.ok(open.lids === 1 && open.glare > 0.6 && open.blur > 0.8);
  assert.deepEqual(wakeSight(2.7), { lids: 1, glare: 0, blur: 0 });
});

test('пробуждение: голова не в склоне за спиной, от удара вскакивает, следов не остаётся', () => {
  const classes = new Set(), kids = Array.from({ length: 3 }, () => ({ style: {} }));
  const el = { style: {}, children: kids, setAttribute() {}, remove() { this.gone = true; } };
  const saved = globalThis.document;
  globalThis.document = {
    createElement: () => el,
    body: { append() {}, classList: { add: (c) => classes.add(c), remove: (...c) => c.forEach((v) => classes.delete(v)), replace: (a, b) => classes.delete(a) && classes.add(b) } },
  };
  try {
    let rang = 0, quiet = 0;
    const sounds = { ring: (s) => { rang = s; return () => quiet++; } };
    const wall = (x, y, z) => (y < 5 || z >= 1 ? STONE : 0); // yaw 0 — смотрит на −Z, спина к +Z
    const w = new WakeUp({ blockAt: wall, sounds, hp: 20 });
    const vec = () => ({ x: 0, y: 0, z: 0, set(x, y, z) { Object.assign(this, { x, y, z }); } });
    const camera = { position: vec(), rotation: vec() };
    w.place(camera, { x: 0.5, y: 5, z: 0.5 }, 1.62, 0);
    assert.ok(camera.position.z > 0.6 && camera.position.z < 0.9 && camera.position.y > 5.2 && camera.position.y < 5.4);
    assert.equal(rang, WAKE_TIME);
    assert.ok(classes.has('waking') && w.update(4, 20) && classes.has('woke'));
    assert.equal(w.update(0.01, 18), false);
    assert.ok(el.gone && quiet === 1 && !classes.size);
  } finally {
    globalThis.document = saved;
  }
});

test('звон: остальные звуки глохнут на время, потом всё подключено как было', () => {
  const s = new SoundSystem(0.7);
  assert.equal(s.ring(4), undefined, 'без звука — молча');
  const links = new Map(), dest = { name: 'dest' };
  const param = () => ({ value: 0, setValueAtTime() {}, exponentialRampToValueAtTime() {}, setTargetAtTime(v) { this.value = v; } });
  const node = () => ({ gain: param(), frequency: param(), connect(to) { links.set(this, to); return to; }, disconnect() { links.delete(this); }, start() {}, stop() {} });
  const tones = [];
  s.ctx = { state: 'running', currentTime: 0, destination: dest, createGain: node, createBiquadFilter: node, createOscillator: () => (tones.push(node()), tones.at(-1)) };
  s.master = node();
  s.master.connect(dest);
  const stop = s.ring(4);
  assert.notEqual(links.get(s.master), dest);
  assert.equal(s.ring(4), undefined, 'второй звон поверх первого не нужен');
  s.setVolume(0);
  assert.equal(s.ringOut.gain.value, 0, 'громкость действует и на звон');
  tones[0].onended();
  stop();
  assert.equal(links.get(s.master), dest);
  assert.equal(s.ringOut, null);
});
