// Искры и дымок над факелом в руке. Кубики — дети самого факела, поэтому видны одинаково от первого лица, у других
// игроков и в окне инвентаря. Полёт считается по часам, без состояния: обновлять и освобождать нечего.
import * as THREE from 'three';

const COUNT = 11, SMOKE_FROM = 8; // последние — дымок
const box = new THREE.BoxGeometry(1, 1, 1);
const paint = (color, opacity = 1) => new THREE.MeshBasicMaterial({ color, fog: false, transparent: opacity < 1, opacity, depthWrite: opacity === 1 });
const hot = paint(0xffe27a), warm = paint(0xff9a2e), red = paint(0xe2541b), smoke = paint(0x5a544e, 0.35);

// Где частица i в момент t (секунды): x, y, z и размер в долях блока, life — прожитая доля жизни 0…1
export function sparkAt(i, t) {
  const grey = i >= SMOKE_FROM;
  const time = t / (grey ? 1.5 : 0.6 + (i % 4) * 0.13) + i * 0.618;
  const life = time - Math.floor(time);
  const turn = i * 2.4 + Math.floor(time) * 1.7; // каждую новую жизнь — в другую сторону
  const r = 0.05 + life * (grey ? 0.1 : 0.13);
  return {
    x: Math.cos(turn) * r + Math.sin(t * 5 + i) * 0.02 * life,
    y: (grey ? 0.18 : 0) + life * (grey ? 0.5 : 0.42),
    z: Math.sin(turn) * r,
    size: grey ? 0.035 + life * 0.04 : 0.065 * (1 - life) + 0.008,
    life,
  };
}

// height — где у модели пламя
export function torchSparks(height) {
  const group = new THREE.Group(), turn = new THREE.Quaternion();
  group.position.y = height;
  for (let i = 0; i < COUNT; i++) {
    const m = new THREE.Mesh(box, i >= SMOKE_FROM ? smoke : hot);
    m.frustumCulled = false;
    group.add(m);
  }
  const step = () => {
    const t = performance.now() / 1000;
    group.quaternion.copy(group.parent ? group.parent.getWorldQuaternion(turn).invert() : turn.identity()); // искры летят вверх, как ни наклони руку
    group.children.forEach((m, i) => {
      const p = sparkAt(i, t);
      m.position.set(p.x, p.y, p.z);
      m.scale.setScalar(p.size);
      if (i < SMOKE_FROM) m.material = p.life < 0.3 ? hot : p.life < 0.65 ? warm : red;
    });
  };
  group.children[0].onBeforeRender = step;
  step();
  return group;
}
