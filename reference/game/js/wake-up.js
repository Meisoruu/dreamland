// Пробуждение в новом одиночном мире: игрок лежит на спине, открывает глаза — яркий свет и размытие, через две
// секунды зрение возвращается, а он садится и встаёт. Всё считается от одного времени t, которое идёт с игрой:
// на паузе замирает и картинка, и звон (его останавливает звуковой контекст).
import { freeDistance } from './camera-view.js';

export const WAKE_TIME = 4.4; // с: столько игрок не управляет собой
const HUD_BACK = 3.9;         // с: панель, сердца и карта возвращаются

// Глаза: [время, высота над ногами (в долях роста стоя), назад от ног, наклон взгляда вверх, крен]
const POSE = [
  [0, 0.17, 0.85, 1.22, 0.1],
  [1.2, 0.17, 0.85, 1.18, 0.05],
  [1.6, 0.2, 0.82, 0.98, -0.03],   // приподнял голову
  [2.4, 0.5, 0.3, 0.08, -0.07],    // сел
  [2.85, 0.51, 0.24, -0.26, -0.02], // смотрит на ноги
  [3.55, 0.7, 0.08, -0.42, 0.06],  // поднимается, наклонившись вперёд
  [WAKE_TIME, 1, 0, 0, 0],
];
const LIDS = [[0, 0], [0.35, 0], [0.6, 0.38], [0.78, 0.14], [1.2, 1]]; // веки: 0 — закрыты, 1 — открыты; с одним морганием
const GLARE = [[0, 1], [0.8, 1], [1.5, 0.55], [2.6, 0]];               // яркий свет
const BLUR = [[0, 1], [1, 1], [1.7, 0.6], [2.6, 0]];                   // размытие

// Плавная кривая по точкам [время, значения…]: без остановки в каждой точке и без вылета за их пределы
export function curve(keys, t, i = 1) {
  const last = keys.length - 1;
  if (t <= keys[0][0]) return keys[0][i];
  if (t >= keys[last][0]) return keys[last][i];
  let k = 0;
  while (t >= keys[k + 1][0]) k++;
  const slope = (a) => (keys[a + 1][i] - keys[a][i]) / (keys[a + 1][0] - keys[a][0]);
  const tangent = (a) => {
    if (a === 0 || a === last) return 0;
    const l = slope(a - 1), r = slope(a);
    return l * r <= 0 ? 0 : (2 * l * r) / (l + r);
  };
  const h = keys[k + 1][0] - keys[k][0], u = (t - keys[k][0]) / h, u2 = u * u, u3 = u2 * u;
  return keys[k][i] * (2 * u3 - 3 * u2 + 1) + tangent(k) * h * (u3 - 2 * u2 + u)
    + keys[k + 1][i] * (3 * u2 - 2 * u3) + tangent(k + 1) * h * (u3 - u2);
}

export const wakePose = (t) => ({ height: curve(POSE, t, 1), back: curve(POSE, t, 2), pitch: curve(POSE, t, 3), roll: curve(POSE, t, 4) });
export const wakeSight = (t) => ({ lids: curve(LIDS, t), glare: curve(GLARE, t), blur: curve(BLUR, t) });

export class WakeUp {
  constructor({ blockAt, sounds = null, hp = Infinity }) {
    this.t = 0;
    this.hp = hp; // ударили — вскакиваем сразу
    this.blockAt = blockAt;
    this.eye = { x: 0, y: 0, z: 0 };
    this.dir = { x: 0, y: 0, z: 0 };
    this.stopRing = sounds?.ring?.(WAKE_TIME);
    this.el = document.createElement('div');
    this.el.id = 'wake';
    this.el.setAttribute('aria-hidden', 'true');
    this.el.innerHTML = '<b></b><i></i><i></i>';
    document.body.append(this.el);
    document.body.classList.add('waking');
    this.#draw();
  }

  // Возвращает false, когда игрок встал
  update(dt, hp) {
    this.t += dt;
    if (this.t >= WAKE_TIME || hp < this.hp) {
      this.stop();
      return false;
    }
    if (this.t >= HUD_BACK) document.body.classList.replace('waking', 'woke');
    this.#draw();
    return true;
  }

  #draw() {
    const { lids, glare, blur } = wakeSight(this.t);
    const [light, top, bottom] = this.el.children;
    light.style.opacity = glare * 0.88;
    const soft = blur > 0.01 ? `blur(${(blur * 18).toFixed(1)}px) brightness(${(1 + glare * 0.9).toFixed(2)})` : 'none';
    this.el.style.backdropFilter = soft;
    top.style.transform = `translateY(${-lids * 105}%)`;
    bottom.style.transform = `translateY(${lids * 105}%)`;
  }

  // Камера уже стоит в глазах стоящего игрока: опускаем её к земле. feet — ноги, eyeH — рост до глаз
  place(camera, feet, eyeH, yaw) {
    const p = wakePose(this.t), { eye, dir } = this;
    eye.x = feet.x;
    eye.y = feet.y + eyeH * p.height;
    eye.z = feet.z;
    dir.x = Math.sin(yaw);
    dir.z = Math.cos(yaw);
    const back = p.back > 0.001 ? freeDistance(this.blockAt, eye, dir, p.back) : 0; // за спиной склон — голова не в нём
    camera.position.set(eye.x + dir.x * back, eye.y, eye.z + dir.z * back);
    camera.rotation.set(camera.rotation.x + p.pitch, yaw, p.roll);
  }

  stop() {
    this.stopRing?.();
    this.el.remove();
    document.body.classList.remove('waking', 'woke');
  }
}
