// Локальные записи эффектов. Банк загружается в меню и декодируется один раз после первого жеста.
import { RECIPES, volumeToGain } from './sound-logic.js';

const MAX_VOICES = 12; // одновременно звучащих звуков — массовая постройка или обвал не перегрузят
const MAX_WEATHER = 7; // оставляем место шагам, ударам и голосам
const SAME_GAP = 0.035; // с: один и тот же звук не чаще (иначе десяток одинаковых сливается в треск)

const RING_LEVEL = 0.045; // звон в ушах: слышно, но не режет слух

export class SoundSystem {
  constructor(volume = 0.7) {
    this.volume = volume;
    this.ctx = null;
    this.master = null;
    this.bank = null;
    this.lastTake = new Map();
    this.voices = 0;
    this.weatherVoices = 0;
    this.lastPlayed = new Map(); // имя → время контекста
    this.played = 0; // всего сыграно (для проверок)
    const Ctx = typeof window !== 'undefined' ? (window.AudioContext ?? window.webkitAudioContext) : undefined;
    this.supported = !!Ctx;
    if (!this.supported) return;
    this.Ctx = Ctx;
    this.data =
      typeof window.fetch === 'function'
        ? window
            .fetch(new URL('../audio/effects.wav', import.meta.url))
            .then((res) => {
              if (!res.ok) throw new Error('HTTP ' + res.status);
              return res.arrayBuffer();
            })
            .catch((err) => {
              console.warn('Не удалось загрузить звуки', err);
              return null;
            })
        : null;
    // Первый жест пользователя — запускаем звук (на телефоне иначе он заблокирован)
    this.ac = new AbortController();
    const wake = () => this.#wake();
    for (const type of ['pointerdown', 'touchend', 'keydown', 'click'])
      window.addEventListener(type, wake, { capture: true, signal: this.ac.signal });
  }

  get running() {
    return this.ctx?.state === 'running';
  }

  #wake() {
    try {
      if (!this.ctx) {
        this.ctx = new this.Ctx();
        this.master = this.ctx.createGain();
        this.master.gain.value = volumeToGain(this.volume);
        this.master.connect(this.ctx.destination);
        const ctx = this.ctx;
        this.ready = this.data
          ?.then(async (bytes) => {
            this.data = null;
            if (!bytes || ctx !== this.ctx) return;
            const bank = await ctx.decodeAudioData(bytes);
            if (ctx === this.ctx) this.bank = bank;
          })
          .catch((err) => console.warn('Не удалось прочитать записи эффектов', err));
      }
      if (this.ctx.state === 'suspended') this.ctx.resume();
      if (this.ctx.state === 'running') this.ac.abort(); // запущен — слушать жесты больше не нужно
    } catch {
      this.supported = false; // звук недоступен — тихо играем без него
    }
  }

  // Музыка из файла (url): скачать, разобрать и сыграть через общую громкость. Прежняя музыка останавливается.
  // Возвращает обещание: true — заиграла
  async playMusic(url) {
    if (!this.supported || this.volume <= 0) return false;
    this.stopMusic();
    if (!this.ctx) this.#wake(); // к добыче дерева жест игрока уже был — контекст можно создать
    if (!this.ctx) return false;
    const data = await (await fetch(url)).arrayBuffer();
    const buffer = await this.ctx.decodeAudioData(data);
    if (this.ctx.state === 'suspended') await this.ctx.resume().catch(() => {});
    const src = this.ctx.createBufferSource();
    src.buffer = buffer;
    src.connect(this.master);
    src.start();
    this.music = src;
    this.musicStarted = this.ctx.currentTime;
    src.onended = () => {
      if (this.music === src) this.music = null;
    };
    return true;
  }

  stopMusic() {
    try {
      this.music?.stop();
    } catch {
      /* уже закончилась */
    }
    this.music = null;
  }

  setVolume(volume) {
    this.volume = volume;
    for (const out of [this.master, this.ringOut]) out?.gain.setTargetAtTime(volumeToGain(volume), this.ctx.currentTime, 0.02);
  }

  // Звон в ушах на seconds секунд: тонкий свист, который тает, а остальные звуки слышны глухо и постепенно проясняются.
  // Возвращает функцию «прекратить сейчас» (или ничего, если звука нет)
  ring(seconds) {
    if (!this.running || this.volume <= 0 || this.ringOut) return;
    const ctx = this.ctx, t = ctx.currentTime, end = t + seconds;
    const out = (this.ringOut = ctx.createGain()), level = ctx.createGain(), low = ctx.createBiquadFilter();
    out.gain.value = volumeToGain(this.volume);
    level.gain.setValueAtTime(0.0001, t);
    level.gain.exponentialRampToValueAtTime(RING_LEVEL, t + 0.4);
    level.gain.setValueAtTime(RING_LEVEL, t + seconds * 0.35);
    level.gain.exponentialRampToValueAtTime(RING_LEVEL * 0.3, t + seconds * 0.8);
    level.gain.exponentialRampToValueAtTime(0.0001, end);
    level.connect(out).connect(ctx.destination);
    const tones = [[4180, 1], [4193, 0.55], [6270, 0.16]].map(([hz, k]) => {
      const osc = ctx.createOscillator(), part = ctx.createGain();
      osc.frequency.value = hz;
      part.gain.value = k;
      osc.connect(part).connect(level);
      osc.start(t);
      osc.stop(end);
      return osc;
    });
    low.type = 'lowpass';
    low.frequency.setValueAtTime(380, t);
    low.frequency.setValueAtTime(380, t + seconds * 0.3);
    low.frequency.exponentialRampToValueAtTime(18000, end);
    this.master.disconnect();
    this.master.connect(low).connect(ctx.destination);
    this.played++;
    let done = false;
    const stop = () => {
      if (done || ctx !== this.ctx) return;
      done = true;
      for (const osc of tones) osc.stop();
      this.master.disconnect();
      this.master.connect(ctx.destination);
      low.disconnect();
      out.disconnect();
      this.ringOut = null;
    };
    tones[0].onended = stop;
    return stop;
  }

  // Два взмаха совпадают с проходами клинка. При смене предмета гасим и запланированный взмах.
  playSwordSpin(duration) {
    if (!this.running || !this.bank || this.volume <= 0 || this.voices >= MAX_VOICES) return;
    const ctx = this.ctx,
      start = ctx.currentTime;
    const gate = ctx.createGain();
    gate.connect(this.master);
    const sources = [0.27, 0.51].map((phase, i) => {
      const pan = ctx.createStereoPanner?.();
      const t = start + duration * phase;
      if (pan) {
        pan.pan.setValueAtTime(i ? -0.36 : 0.36, t);
        pan.pan.linearRampToValueAtTime(i ? 0.48 : -0.36, t + 0.16);
        pan.connect(gate);
      }
      return this.#sample('swing', pan || gate, t, i ? 1.12 : 0.96);
    });
    this.voices++;
    this.played++;
    let left = sources.length;
    for (const src of sources)
      src.onended = () => {
        if (--left) return;
        this.voices--;
        gate.disconnect();
      };
    return () => {
      if (!left) return;
      gate.gain.setTargetAtTime(0, ctx.currentTime, 0.005);
      for (const src of sources) src.stop(ctx.currentTime + 0.03);
    };
  }

  // В банке между дублями есть тишина. Длительность start задаётся в секундах исходной записи.
  #sample(name, output, time, rate = 1) {
    const takes = RECIPES[name];
    const last = this.lastTake.get(name);
    const skipLast = last !== undefined && takes.length > 1;
    let index = Math.floor(Math.random() * (skipLast ? takes.length - 1 : takes.length));
    if (skipLast && index >= last) index++;
    this.lastTake.set(name, index);
    const [offset, duration] = takes[index];
    const src = this.ctx.createBufferSource();
    src.buffer = this.bank;
    src.playbackRate.value = rate * (0.98 + 0.04 * Math.random());
    src.connect(output);
    src.start(time, offset, duration);
    return src;
  }

  // Громкость эффекта учитывает расстояние и подкрадывание.
  play(name, gain = 1, pan = 0) {
    const r = RECIPES[name];
    if (
      !Array.isArray(r) ||
      !this.bank ||
      !this.running ||
      gain <= 0.01 ||
      this.voices >= MAX_VOICES ||
      this.volume <= 0
    )
      return false;
    const weather = ['wind', 'rain', 'rainWood'].includes(name);
    if (weather && this.weatherVoices >= MAX_WEATHER) return false;
    const ctx = this.ctx,
      t = ctx.currentTime;
    if (t - (this.lastPlayed.get(name) ?? -1) < SAME_GAP) return false;
    this.lastPlayed.set(name, t);

    if (/^(wind|rain|thunder|bird|cricket|moo|calf|cluck|chick|bleat|lamb)/.test(name))
      gain *= 1 - 0.93 * (this.cave || 0);
    const bus = ctx.createGain();
    bus.gain.value = gain * (0.91 + 0.09 * Math.random());
    const stereo = pan && ctx.createStereoPanner?.();
    if (stereo) {
      stereo.pan.value = Math.max(-1, Math.min(1, pan));
      bus.connect(stereo).connect(this.master);
    } else bus.connect(this.master);
    if (this.cave > 0.05 && ctx.createDelay && /^(step:|hit:|break:|place:|land|dusk_|rustle_|crag_|skeleton_)/.test(name)) {
      const room = this.room || 0;
      const low = ctx.createBiquadFilter();
      low.type = 'lowpass';
      low.frequency.value = 2600 - room * 1250;
      bus.connect(low);
      for (const scale of [1, 1.63]) {
        const delay = ctx.createDelay(),
          echo = ctx.createGain();
        delay.delayTime.value = (0.039 + 0.14 * room) * scale;
        echo.gain.value = (this.cave * (0.08 + 0.19 * room)) / scale;
        low.connect(delay).connect(echo).connect(this.master);
      }
    }
    this.voices++;
    if (weather) this.weatherVoices++;
    this.played++;
    const src = this.#sample(name, bus, t);
    src.onended = () => {
      this.voices--;
      if (weather) this.weatherVoices--;
      bus.disconnect();
      if (stereo) stereo.disconnect();
    };
    return true;
  }

  dispose() {
    this.ac?.abort();
    try {
      this.ctx?.close();
    } catch {
      /* уже закрыт */
    }
    this.ctx = null;
    this.bank = null;
    this.data = null;
  }
}
