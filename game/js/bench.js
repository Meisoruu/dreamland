// Проверка FPS из главного меню: во временном мире с одним и тем же зерном игрок осматривается, потом летит над
// землёй. Здесь — ход проверки, счёт кадров и текст отчёта; мир открывает main.js, движение игрока берёт game.js.

export const BENCH = {
  settle: 2.5,    // с: не меньше столько ждём, пока мир успокоится (шейдеры, первые чанки)
  settleMax: 25,  // с: дольше чанки не ждём — на слабом компьютере очередь может не опустеть
  look: 8,        // с: полный оборот на месте
  fly: 14,        // с: полёт со скоростью полёта на бегу — мир всё время достраивается
  above: 14,      // блоков над самой высокой землёй впереди
};
export const STAGES = { look: 'Осмотр на месте', fly: 'Полёт, мир достраивается' };

const avg = (list) => (list.length ? list.reduce((a, b) => a + b, 0) / list.length : 0);

// gaps — промежутки между кадрами, мс; works — сколько из них готовила кадр игра, мс.
// low — FPS на худшем проценте кадров: по нему видно рывки, которых не видно в среднем
export function summarize(gaps, works = []) {
  if (!gaps.length) return null;
  const sorted = [...gaps].sort((a, b) => b - a), worst = sorted.slice(0, Math.max(1, Math.ceil(gaps.length / 100)));
  return {
    frames: gaps.length, fps: 1000 / avg(gaps), low: 1000 / avg(worst), gapMax: sorted[0],
    work: avg(works), workMax: works.reduce((a, b) => Math.max(a, b), 0),
  };
}

// Что значат числа — одной строкой. fps и low — за всю проверку
export function verdict({ fps, low }) {
  if (fps < 30) return 'Игре тяжело: уменьшите дальность прорисовки и качество графики.';
  if (low < 25) return 'В среднем хорошо, но бывают рывки: попробуйте меньшую дальность прорисовки.';
  if (fps < 60) return 'Играть можно. Для плавности снизьте качество графики или дальность.';
  return 'Игра идёт плавно.';
}

export class Benchmark {
  constructor({ onStage = () => {}, onDone = () => {} } = {}) {
    this.onStage = onStage;
    this.onDone = onDone;
    this.stage = 'settle';
    this.t = 0;
    this.data = { look: { gaps: [], works: [] }, fly: { gaps: [], works: [] } };
    this.input = { forward: 0, strafe: 0, jump: false, sneak: false, sprint: false, cancelSprint() {} };
    this.calls = this.triangles = 0;
  }

  // Управление игроком в этом кадре (вместо клавиш): game.js зовёт перед движением
  steer(game, dt) {
    const p = game.player, inp = this.input;
    p.pitch = -0.12;
    if (this.stage === 'look') p.yaw += (dt * Math.PI * 2) / BENCH.look;
    if (this.stage !== 'fly') return inp;
    p.fly = p.flyAllowed;
    p.pitch = -0.3;
    const dx = -Math.sin(p.yaw), dz = -Math.cos(p.yaw), gen = game.world.gen;
    let ground = 0;
    for (let d = 0; d <= 48; d += 8) ground = Math.max(ground, gen.column(Math.floor(p.pos.x + dx * d), Math.floor(p.pos.z + dz * d)).h, gen.sea ?? 0);
    const want = ground + BENCH.above - p.pos.y;
    inp.forward = 1;
    inp.sprint = true;
    inp.jump = want > 1;
    inp.sneak = want < -3;
    return inp;
  }

  // Кадр показан: gap — мс с прошлого кадра, work — сколько его готовила игра, info — счётчики отрисовки, queue — очередь чанков
  frame(gap, work, info, queue) {
    if (this.stage === 'done') return;
    this.t += gap / 1000;
    if (this.stage === 'settle') {
      if (this.t >= BENCH.settle && (this.t >= BENCH.settleMax || !queue())) this.#next('look');
      return;
    }
    const d = this.data[this.stage];
    d.gaps.push(gap);
    d.works.push(work);
    this.calls = Math.max(this.calls, info.calls);
    this.triangles = Math.max(this.triangles, info.triangles);
    if (this.t >= BENCH[this.stage]) this.#next(this.stage === 'look' ? 'fly' : 'done');
  }

  // Сколько секунд осталось (пока мир успокаивается — неизвестно)
  get left() {
    return this.stage === 'look' ? BENCH.look - this.t + BENCH.fly : this.stage === 'fly' ? Math.max(0, BENCH.fly - this.t) : null;
  }

  #next(stage) {
    this.stage = stage;
    this.t = 0;
    if (stage === 'done') this.onDone(this.result());
    else this.onStage(stage);
  }

  result() {
    const { look, fly } = this.data;
    return {
      look: summarize(look.gaps, look.works), fly: summarize(fly.gaps, fly.works),
      all: summarize([...look.gaps, ...fly.gaps], [...look.works, ...fly.works]), calls: this.calls, triangles: this.triangles,
    };
  }
}

// Отчёт для «Скопировать лог». about — строки «название: значение» о компьютере и настройках
export function benchReport(result, about) {
  const line = (s) => `средний ${Math.round(s.fps)} FPS, худший 1% кадров ${Math.round(s.low)} FPS, самый долгий кадр ${s.gapMax.toFixed(1)} мс, `
    + `игра готовит кадр ${s.work.toFixed(1)} мс (худший ${s.workMax.toFixed(1)}), кадров ${s.frames}`;
  return [
    '--- проверка FPS ---',
    `Всего: ${line(result.all)}`,
    ...Object.entries(STAGES).map(([id, name]) => `${name}: ${line(result[id])}`),
    `Больше всего за кадр: draw calls ${result.calls}, треугольников ${result.triangles}`,
    ...Object.entries(about).map(([k, v]) => `${k}: ${v}`),
  ].join('\n');
}
