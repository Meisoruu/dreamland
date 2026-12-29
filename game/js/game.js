// Игровая сессия: мир, игрок, сеть, другие игроки, день и ночь, здоровье, интерфейс.
// Сервер главный: свои изменения блоков показываем сразу, но сервер может их отменить.
// Выживание: жажду и отравление считает сервер (needs, harm), клиент их показывает; взаимодействие с водой и костром
// (use-logic.js) просит сервер набрать воду, подбросить топливо, кипятить, пить.

import * as THREE from 'three';
import { ToolView } from './tool-view.js';
import { World } from './world.js';
import { Player } from './player.js';
import { Input } from './input.js';
import { RemotePlayers, OwnPlayer } from './players.js';
import { CameraView, FIRST, BACK, FRONT } from './camera-view.js';
import { rayBox } from './block-shapes.js';
import { HandLight, brighten, brightest } from './hand-light.js';
import { GEAR, fireRules } from './gear.js';
import { Chat } from './chat.js';
import { Sky } from './sky.js';
import { FallingBlocks } from './falling.js';
import { PendingBlocks } from './pending.js';
import { Clouds } from './clouds.js';
import { Graphics } from './graphics.js';
import { HOME, DIR } from './home-models.js';
import { HomeView } from './home-view.js';
import { F, goods, cook, crops } from './farm-data.js';
import {Season} from './season.js';
import { FURNACE } from './blocks.js';
import { ITEMS, breakTime, blockOfItem, itemOfBlock } from './items.js';
import { lightBrightness, effectiveLevel, blockBrightness, HELD_LIGHTS } from './sky-model.js';
import { unpackInventory, apply as applyInv, gearOf, wornItems, ARMOR_START, HOTBAR as BAR } from './inventory.js';
import { InventoryUI, fillSlot } from './inventory-ui.js';
import { setIconAtlas, itemIcon, refreshToolIcons } from './item-icons.js';
import { likeStone } from './wood-tools.js';
import { WakeUp } from './wake-up.js';
import { CampfireFX } from './campfire-fx.js';
import { AmbientParticles } from './ambient-particles.js';
import { applyHarm, fallDamage } from './survival.js';
import { climbPose } from './climb.js';
import { airBubbles, createAir, stepAir } from './air-logic.js';
import { createBurnState, stepBurn } from './burning-logic.js';
import { UseControl, HpSync, chooseUse, regenStep, thirstRow, boilCancelText } from './use-logic.js';
import { DroppedItems } from './dropped.js';
import { Cracks } from './cracks.js';
import {EnemyView} from './enemy-view.js'
import { Minimap, ZOOMS } from './minimap.js';
import { GraveMarkers } from './grave-markers.js';
import {species} from './enemy-config.js'
import { SheepView } from './sheep-view.js';
import { FACE_NAMES } from './sheep-faces.js';
import {CaveDebug} from './cave-debug.js';
import {CaveView} from './cave-view.js';
import { SheepDebug } from './sheep-debug.js';
import { worldClock } from './cloud-field.js';
import { StepTracker, soundPan, hitSound, stepSound, breakSound, placeSound, distanceGain } from './sound-logic.js';
import { debugLine, pausePlayerList } from './net-ui.js';
import { sprintFovTarget, smoothFov } from './fov-logic.js';
import { C,LAND,isLava,STONE,BLOCKS, AIR, LEAVES, LEAF_KIND, SAND_KIND, BEDROCK, CACTUS, BOX_MODELS, isLiquid, isWaterSource, liquidContainsPoint, leftAfter, plantHolds, PLANKS, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, isCampfire } from './blocks.js';
import { isRoots, rootsFor, rootsHeld } from './roots.js';
import { BIOME_NAMES } from './biomes.js';
import { CHUNK, HEIGHT, REACH, TICK_RATE, CACTUS_KNOCKBACK, PLAYER_HALF_W, SURVIVAL, PAUSE, SPEED, eyeHeight, bodyHeight } from './config.js';

const EYE_RATE = 30;                // 1/с: глаза при приседании догоняют нужную высоту (95% за 0.1 с)
const HIT_W = PLAYER_HALF_W + 0.05; // полуширина другого игрока для прицела (с запасом на сеть)

// Строка в общий лог: консоль и (в приложении) файл журнала
const log = (text) => {
  console.warn(text);
  window.desktop?.log?.(text);
};
const PITCH_LIMIT = Math.PI / 2 - 0.01;
const LOAD_RADIUS = 2;            // чанков вокруг, которые должны быть готовы до старта
const SEND_EVERY = 1 / TICK_RATE; // позиция на сервер 20 раз в секунду
const MAX_HP = 20;                // 10 сердечек
const CACTUS_DAMAGE_EVERY = 0.5;  // с
const ATTACK_REACH = 3.5;         // блоков: до скольких достаёт удар по игроку
const ATTACK_EVERY = 0.45;        // с между ударами (сервер — не чаще 0.4 с)
const MINE_BEAT = { stone_pickaxe: 0.24, stone_axe: 0.34, stone_shovel: 0.3 }; // с между взмахами инструментов с анимацией добычи
const PVP_KNOCKBACK = 4;          // блоков/с — отбрасывание от удара
const RESPAWN_RETRY = 5;          // с: нет ответа сервера на возрождение — спросить ещё раз
const BOIL_SOUND_EVERY = 0.8;     // с: соседние записи кипения перекрываются на 0,34 с
const STEAM_EVERY = 0.18;         // с: клуб пара над костром, пока кипит
const BUBBLES_RANGE = 48;         // блоков: дальше пузырьков над отравленными не видно

const STILL = { forward: 0, strafe: 0, jump: false, sneak: false, sprint: false, cancelSprint() {} }; // управление, пока игрок просыпается

export class Game {
  constructor({ renderer, scene, camera, atlas, isTouch, settings, net, welcome, ui, binds, sounds = null, skin = null, wake = false, bench = null }) {
    this.bench = bench;               // проверка FPS (bench.js): игроком управляет она, паузы нет
    this.binds = binds;               // какая клавиша что делает (настройки → «Управление»)
    this.sounds = sounds;             // звуки (этап 8); нет — тишина
    this.steps = new StepTracker();
    this.swimT = 0;
    this.renderer = renderer;
    this.scene = scene;
    this.camera = camera;
    this.fovBase = camera.fov || 75;
    this.fovCurrent = this.fovBase;
    this.atlas = atlas;
    this.isTouch = isTouch;
    this.net = net;
    this.local = welcome.local === true;
    this.settings = settings;
    this.ui = ui; // { onProgress, onReady, onExit, openSettings }
    this.myId = welcome.id;
    this.host = welcome.host;
    this.nick = welcome.nick;
    this.skin = skin; // свой скин { data, canvas, slim } или null
    this.dayLength = welcome.dayLength;
    this.time = welcome.time;
    this.day = welcome.day ?? 0;       // номер суток: время мира без скачка через полночь (облака)
    this.skyState = welcome.sky;       // ветер и облачность (облака считаются из них и времени)
    // Инвентарь: inv — как видит игрок (ответ сервера + ещё не подтверждённые свои действия invPending)
    this.mode = welcome.mode ?? 'survival';
    this.inv = unpackInventory(welcome.inv);
    this.invSeq = 0;
    this.invPending = [];
    this.dig = null;        // добыча блока под прицелом { key, x, y, z, p (0…1), hit }
    this.targetPlayer = null; // id игрока под прицелом (бои) или null
    this.tmpLight = new THREE.Color();
    this.digCooldown = 0;
    this.attackCooldown = 0;
    setIconAtlas(atlas.canvas);

    scene.background = new THREE.Color(0x87ceeb);
    scene.fog = new THREE.Fog(0x87ceeb, 20, 100);
    this.world = new World(scene, welcome.seed, atlas.texture, settings.radius,{caves:welcome.caves,flora:welcome.flora,trees:welcome.trees,land:welcome.land});
    this.blockAt = (x, y, z) => this.world.getBlock(x, y, z);
    this.pending = new PendingBlocks(); // свои изменения блоков, ещё не подтверждённые сервером
    // Изменения мира приходят по чанкам: запрос — когда чанк создан, ответ — сообщение chunk
    this.world.onNeed = (list) => this.net.send({ type: 'chunks', list });
    this.spawn = this.world.gen.findSpawn();
    this.applySettings(settings);

    this.player = new Player(this.world);
    this.player.autoJump = isTouch;
    this.player.flyAllowed = welcome.fly === true; // хост разрешил полёт (/fly)
    this.player.pos.set(welcome.pos.x, welcome.pos.y, welcome.pos.z);
    this.hp = welcome.hp ?? MAX_HP;     // сохранённое на сервере здоровье
    this.hpSync = new HpSync(this.hp);  // своё здоровье — серверу после каждого изменения
    this.regen = { t: 0 };              // накопитель лечения
    this.hurtT = 0;    // с момента последнего урона
    this.cactusT = 0;  // накопитель урона от кактуса
    // Жажда (0…20) и отравление (секунд осталось) — с сервера; on — жажда действует (выживание и /thirst вкл)
    this.needs = { th: welcome.needs?.th ?? SURVIVAL.thirst.max, ps: welcome.needs?.ps ?? 0, on: welcome.thirst === true };
    this.airState = createAir();
    this.airBubbleT = 0;
    this.burnState = createBurnState();
    this.poisoned = this.needs.ps > 0; // по словам сервера (начало отравления — звук и подсказка)
    this.boil = null;                  // кипячение на костре: { x, y, z, dur, t, soundT, steamT }
    this.aimWater = null;              // первый блок воды под прицелом (взаимодействие бутылкой или рукой)

    this.sky = new Sky(scene); // прежнее небо — только если шейдеры выключены (откат)
    this.falling = new FallingBlocks({
      world: this.world, scene, texture: atlas.texture,
      patch: (m) => this.graphics?.patch(m, 'entity'), unpatch: (m) => this.graphics?.unpatch(m),
    });
    this.remote = new RemotePlayers(scene, document.getElementById('nametags'));
    // Графика (этап 11): шейдерное небо, туман цвета неба, вода, листва, финальная обработка, «Авто»
    this.graphics = new Graphics({
      renderer, scene, camera, isTouch, mode: settings.graphics,
      world: this.world, falling: this.falling, classicSky: this.sky, log,
    });
    this.remote.decorate = (a) => { for (const m of a.materials) this.graphics.patch(m, 'entity'); };
    this.remote.undecorate = (a) => { for (const m of a.materials) this.graphics.unpatch(m); };
    for (const p of welcome.players) this.remote.add(p);
    this.playersList = [];
    this.#sendSkin(welcome);
    // Облака: живые (постройки и игроки раздвигают их), простые или выключены — из настроек
    this.clouds = new Clouds({
      scene, renderer, seed: welcome.seed, offset: this.world.gen.offset, mode: settings.clouds, radius: settings.radius, log, shared: this.graphics.u,
    });
    this.graphics.onCloudsFailed = () => this.clouds.setMode('off');
    this.tools = new ToolView(this.nick, this.sounds, this.skin);
    this.tools.ready.then(() => refreshToolIcons(document));
    this.dropped = new DroppedItems({ blockAt: this.blockAt, tools: this.tools, scene, texture: atlas.texture, patch: (m) => this.graphics.patch(m, 'entity'), unpatch: (m) => this.graphics.unpatch(m) });
    this.me = new OwnPlayer(scene, this.nick, this.skin); // своя модель — для третьего лица
    this.remote.decorate(this.me.avatar);
    this.tools.items = this.remote.items = this.me.items = this.dropped;
    this.cracks = new Cracks(scene);
    this.sheepView = new SheepView({ scene, patch: (m) => this.graphics.patch(m, 'entity'), sounds });
    this.targetSheep = null; // id овцы под прицелом или null
    // Костры: огонь, дым, треск, свет и частицы (пар, брызги, пузырьки отравления)
    this.ambientParticles = new AmbientParticles(scene, m => this.graphics.patch(m, 'entity'), this.world);
    this.campfx = new CampfireFX({
      scene, patch: (m) => this.graphics.patch(m, 'entity'), sounds, graphics: this.graphics,
      blockAt: (x, y, z) => this.world.getBlock(x, y, z),
    });
    this.litFires = new Set(); // "x,y,z" горящих костров, о которых знает campfx
    this.fireSweepT = 0;
    // Взаимодействие: набрать воду, подбросить топливо, кипятить — нажатием; пить — удержанием; иначе — поставить блок
    this.useCtl = new UseControl({
      send: (m) => this.net.send(m),
      seq: () => ++this.invSeq, // тот же счётчик, что у действий с инвентарём: ответ inv сверит всё
      on: {
        place: () => this.#placeBlock(),
        station: (c) => this.#openStation(c),
        hint: (text) => this.#flashName(text),
        equip: () => this.#invAct({ op: 'equip', slot: this.selected }),
        used: (c) => this.#used(c),
        start: (kind) => this.#drinkAnim(kind === 'drink'),
        stop: () => this.#drinkAnim(false),
        drank: () => this.#drinkAnim(false),
        gulp: () => this.sounds?.play('drink'),
        sip: (x, y, z) => this.#sipFx(x, y, z),
      },
    });

    this.highlight = new THREE.Group();
    this.highlightMaterial = new THREE.LineBasicMaterial({ color: 0x000000, transparent: true, opacity: 0.55 });
    this.highlightModel = null;
    this.highlight.visible = false;
    scene.add(this.highlight);
    this.target = null;

    this.selected = 0;
    this.dom = {
      hud: document.getElementById('hud'),
      crosshair: document.getElementById('crosshair'),
      info: document.getElementById('info'),
      touch: document.getElementById('touch'),
      pause: document.getElementById('pause'),
      hotbar: document.getElementById('hotbar'),
      blockName: document.getElementById('block-name'),
      hearts: document.getElementById('hearts'),
      air: document.getElementById('air'),
      burn: document.getElementById('burn'),
      thirst: document.getElementById('thirst'),
      drops: document.getElementById('drops'),
      poisonIcon: document.getElementById('poison-icon'),
      poison: document.getElementById('poison'),
      boil: document.getElementById('boil'),
      boilText: document.getElementById('boil-text'),
      boilFill: document.getElementById('boil-fill'),
      hand: document.getElementById('hand'),
      handImg: document.querySelector('#hand img'),
      handLight: document.querySelector('#hand-light feColorMatrix'),
      drinkBtn: document.getElementById('btn-drink'),
      hurt: document.getElementById('hurt'),
      tablist: document.getElementById('tablist'),
      netstatus: document.getElementById('netstatus'),
      debug: document.getElementById('debug'),
      flyBtn: document.getElementById('btn-fly'),
      downBtn: document.getElementById('btn-down'),
      pausePlayers: document.getElementById('pause-players'),
    };
    this.#buildHotbar();
    this.#renderHearts();

    this.chat = new Chat({
      isTouch, binds,
      onSend: (text) => this.net.send({ type: 'chat', text }),
      onOpen: () => { this.input.enabled = false; this.input.release(); this.input.unlock(); },
      onClose: () => { if (this.state === 'playing' && !this.paused) { this.input.enabled = true; this.input.lock(); } },
    });
    this.input = new Input({ canvas: renderer.domElement, isTouch, binds, sensitivity: settings.sensitivity });
    this.invUI = new InventoryUI({
      hand: { selected: () => this.#held(), items: this.dropped, worn: () => wornItems(this.inv) },
      root: document.getElementById('inventory'), nick: this.nick, skin: this.skin, isTouch, binds,
      onAction: (a) => this.#invAct(a),
      onClose: () => this.#closeInventory(),
      onSettings: () => {
        this.invUI.close();
        this.pause();
        this.ui.openSettings();
      },
    });
    this.invUI.setCreative(this.mode === 'creative');

    this.ac = new AbortController();
    this.home=new HomeView(this,this.ac.signal);this.season=new Season(this,this.ac.signal);
    const sig = { signal: this.ac.signal };
    this.caveDebug=new CaveDebug(this);this.caveView=new CaveView(this);this.debug = false;
    // Отладка — работает и на паузе, и в окне инвентаря, но не пока набирают сообщение
    const debugging = {
      debug: () => this.toggleDebug(), // FPS, время кадра, очереди чанков, draw calls
      sheepFace: () => this.#cycleSheepFace(false), // следующее лицо у ближайшей овцы — только у себя, для проверки лиц
      sheepFaceOff: () => this.#cycleSheepFace(true),
      sheepAnim: () => this.#cycleSheepAnim(false), // следующий клип анимации (название — над овцой)
      sheepAnimOff: () => this.#cycleSheepAnim(true),
      mobs: () => { // панель: выбрать овцу, включить состояние, клип, лицо; создать противника
        this.sheepDebug.toggle();
        this.net.send({ type: 'enemyDebug', open: this.sheepDebug.open });
      },
    };
    binds.listen(window, (acts, e) => {
      if (this.chat.isOpen) return;
      for (const a of acts) {
        if (debugging[a]) {
          e.preventDefault();
          debugging[a]();
        } else if (a.startsWith('cave')) this.caveDebug.key(a);
      }
    }, sig);
    window.addEventListener('blur', () => {
      if (this.local && this.settings.pauseOnFocus !== false) this.pause();
    }, sig);
    document.addEventListener('visibilitychange', () => {
      if (this.local && document.visibilityState !== 'visible' && this.settings.pauseOnFocus !== false) this.pause();
    }, sig);
    // Лицо и анимация овцы из консоли браузера: sheepFace('wink'), sheepFace('wink', 5), sheepFace() — вернуть;
    // sheepAnim('happyHop'), sheepAnim('walk', 6) — цикл 6 с, sheepAnim() — список, sheepAnim('стоп')
    window.sheepFace = (name = null, seconds) => this.#sheepFace(name, seconds);
    window.sheepAnim = (name, seconds) => this.#sheepAnim(name, seconds);
    this.sheepDebug = new SheepDebug(this);
    this.graves = new GraveMarkers(scene, document.getElementById('nametags')); // где лежат вещи после смерти
    this.minimap = new Minimap(this.world, () => this.#mapState());
    this.minimap.setMode(settings.minimap, settings.minimapZoom);
    if (isTouch) this.minimap.el.addEventListener('click', () => this.#action('mapZoom'), sig);
    this.enemies=new EnemyView(this,welcome,sig);this.enemyRev=0;this.targetEnemy=null;
    this.lightAtFn = (x, y, z) => this.#lightAt(x, y, z); // один раз — не создавать функцию в каждом кадре
    // Овцы смотрят на игрока по id: я или другой игрок
    this.sheepView.lookPos = (id) => (id === this.myId ? this.player.pos : this.remote.list.get(id)?.pos ?? null);
    this.animLabel = document.createElement('div');
    this.animLabel.className = 'anim-label';
    this.animLabel.hidden = true;
    document.body.append(this.animLabel);
    this.animWatch = null; // { id, until } — над какой овцой показывать название клипа
    this.tmpLabel = new THREE.Vector3();
    this.dom.pause.querySelector('[data-action="resume"]').addEventListener('click', () => this.resume(), sig);
    this.dom.pause.querySelector('[data-action="settings"]').addEventListener('click', () => this.ui.openSettings(), sig);
    this.dom.pause.querySelector('[data-action="quit"]').addEventListener('click', () => this.exit(), sig);

    const lan = document.getElementById('open-lan');
    const status = document.getElementById('lan-status');
    lan.hidden = !this.local || !this.ui.openLan;
    lan.disabled = false;
    status.hidden = true;
    lan.addEventListener('click', async () => {
      lan.disabled = true;
      try {
        const { port, addresses } = await this.ui.openLan();
        if (sig.signal.aborted) return;
        this.local = false;
        this.sounds?.ctx?.resume?.().catch?.(() => {});
        lan.hidden = true;
        const endpoints = addresses.map(a => (a.kind === 'локальная сеть' ? '' : a.kind + ': ') + a.address + ':' + port);
        status.textContent = endpoints.length ? 'Мир открыт до выхода в меню. ' + endpoints.join(' · ')
          : 'Порт ' + port + ' открыт. Подключите компьютер к локальной сети.';
        status.hidden = false;
        this.notify(status.textContent);
      } catch (err) {
        if (sig.signal.aborted) return;
        status.hidden = false;
        status.textContent = err.message;
        lan.disabled = false;
      }
    }, sig);
    net.handler = (m) => this.#onMessage(m);
    net.onStatus = (s) => this.#onNetStatus(s);

    this.state = 'loading'; // loading → playing → closed
    this.paused = false;
    this.wake = wake;     // мир только что создан: игрок в нём просыпается
    this.waking = null;   // WakeUp, пока встаёт
    this.timers = { send: 0, hud: 0 };
    this.eyeH = eyeHeight(false);        // высота глаз над ногами: к 1.27 в приседе и обратно — плавно (#syncCamera)
    this.view = new CameraView(camera, this.blockAt); // первое лицо, со спины, спереди
    this.handLight = new HandLight();    // свет на руке, предмете и своей модели
    this.glows = [this.handLight.glow];  // светящиеся предметы в руках: свой и у ближайших игроков
    this.aimEye = new THREE.Vector3();   // луч прицела (без новых векторов каждый кадр)
    this.aimDir = new THREE.Vector3();
    this.lastSent = '';
    this.blockEvent = false;
    this.#syncCamera();
    // Шейдеры собираются сейчас, на экране загрузки, а не при первом появлении объекта в кадре
    this.prewarmMs = this.graphics.prewarm([...this.dropped.warmMaterials(), this.cracks.mesh.material, this.enemies.batch.material, this.enemies.skeletons.material, this.graves.mat]);
  }

  // Спит или ещё не встал: рук не видно, ничего не делает
  get resting() {
    return !!this.home.sleeping || !!this.waking;
  }

  // Отрисовка кадра (main.js): через графику — напрямую или с финальной обработкой
  render() {
    this.graphics.render();
    if (!this.view.third && !this.respawning && !this.resting && !this.dom.hand.matches('.up,.snack,.swing')) this.tools.render(this.renderer, this.camera.aspect, this.#held(), this.handLight.color);
  }

  // --- Цикл ---

  update(dt) {
    if (this.state === 'closed') return;
    if (this.local && this.paused) return;
    dt = Math.min(dt, 0.1);
    const p = this.player;
    this.attackCooldown = Math.max(0, this.attackCooldown - dt);
    const fix = Math.max(-dt * 0.1, Math.min(dt * 0.1, this.clockFix ?? 0));
    this.clockFix = (this.clockFix ?? 0) - fix;
    this.time += dt + fix;
    if (this.time < 0) {
      this.time += this.dayLength;
      this.day--;
    }
    if (this.time >= this.dayLength) {
      this.time -= this.dayLength;
      this.day++;
    }

    if (this.state === 'loading') {
      this.world.update(p.pos.x, p.pos.z, 40);
      const progress = this.world.progressAround(p.pos.x, p.pos.z, LOAD_RADIUS);
      this.ui.onProgress(progress);
      if (progress >= 1) this.#begin();
      return;
    }

    this.input.update(dt);
    const [lx, ly] = this.input.consumeLook();
    let actions = this.input.consumeActions();
    if (this.waking && !this.paused) {
      actions = actions.filter((a) => a === 'pause');
      this.input.attack = this.input.use = false;
      this.input.held = null;
      if (!this.waking.update(dt, this.respawning ? 0 : this.hp)) this.waking = null;
    }
    if (!this.paused && this.waking) {
      for (const a of actions) this.#action(a);
      if (!this.paused) p.update(dt, STILL);
    } else if (!this.paused) {
      p.yaw -= lx;
      p.pitch = Math.max(-PITCH_LIMIT, Math.min(PITCH_LIMIT, p.pitch - ly));
      for (const a of actions) this.#action(a);
      if (this.respawning) {
        // Ждём, пока сервер перенесёт на точку появления (до этого стоим на месте)
        this.respawning.t += dt;
        if (this.respawning.t > RESPAWN_RETRY) {
          this.respawning.t = 0;
          this.net.send({ type: 'respawn' });
        }
      } else {
        const px = p.pos.x, pz = p.pos.z, wasGround = p.onGround, wasWater = p.inWater, vy = p.vel.y;
        p.pace = gearOf(this.inv).speed;
        if (!this.home.sleeping) p.update(dt, this.bench?.steer(this, dt) ?? this.input);
        this.#health(dt);
        this.#landing();
        this.#playerSounds(dt, Math.hypot(p.pos.x - px, p.pos.z - pz), wasGround, wasWater, vy);
      }
    }
    this.tools.update(dt, this.respawning || this.resting ? null : this.#held(), this.selected, this.view.third);
    this.#updateFov(dt);
    this.falling.update(dt, this.lightAtFn);
    if (this.blockEvent) {
      this.blockEvent = false;
      p.unstuck(); // на игрока упал или поставлен блок — выталкиваем вверх
    }
    if (p.pos.y < -20) this.#respawn('Вы упали за край мира');

    this.world.update(p.pos.x, p.pos.z, this.isTouch ? 5 : 7);
    this.#syncCamera(dt);
    this.#updateTarget();
    this.#mine(dt);
    this.#useHold(dt);
    this.#survivalTick(dt);
    this.season.update(dt);this.#environment(dt);
    this.#handLight(dt);
    this.dropped.update(dt, this.camera, this.lightAtFn);
    this.home.update(dt);
    this.campfx.update(dt, this.camera, this.lightAtFn);
    this.sheepView.update(dt, this.camera, this.lightAtFn, worldClock(this.day, this.time));
    this.enemies.update(dt);
    this.sheepDebug.refresh(dt);
    this.#updateAnimLabel();
    this.clouds.update({
      t: worldClock(this.day, this.time), sky: this.season.sky(this.skyState), phase: this.time / this.dayLength,
      camera: this.camera, fog: this.scene.fog, players: this.#cloudPlayers(), useSky: this.graphics.fancy,
    });
    // «Авто»: раз в секунду по замеру FPS; на телефоне может попросить меньшую дальность (не сохраняется)
    const auto = this.graphics.autoTick(this.rate?.stats, {
      fpsLimit: this.fpsLimit, radius: this.world.renderRadius,
      active: !this.bench && !this.paused && document.visibilityState === 'visible',
    });
    if (auto?.radius) this.#setRadius(auto.radius);
    this.remote.update(dt, this.camera);
    this.#ownModel(dt);
    this.#remoteFx(dt);
    this.#network(dt);
    this.graves.update(dt, this.camera);
    this.minimap.setVisible(!this.sheepDebug.open);
    this.minimap.update(dt);
    this.#hud(dt);
  }

  #begin() {
    this.state = 'playing';
    this.player.unstuck();
    this.dom.hud.hidden = false;
    this.dom.hotbar.hidden = false;
    this.dom.hearts.hidden = false;
    this.dom.hand.hidden = false; // за нижним краем экрана, пока не пьёшь
    this.dom.touch.hidden = !this.isTouch;
    this.input.enabled = !this.bench;
    if (this.bench) this.net.send({ type: 'chat', text: '/fly' });
    this.chat.show(true);
    this.#renderNeeds();
    this.#renderAir();
    this.ui.onReady();
    if (this.wake) this.waking = new WakeUp({ blockAt: this.blockAt, sounds: this.sounds, hp: this.hp });
    this.wake = false;
    this.#sendMove(true);
  }

  #action(a) {
    if (a === 'fly' || a === 'flyJump') this.#toggleFly(a === 'fly');
    if (a === 'pause') this.pause();
    if (a === 'camera') this.view.next();
    if (a === 'map') this.#setMap({ minimap: this.settings.minimap === 'off' ? (this.lastMap ?? 'north') : 'off' });
    if (a.startsWith('mapZoom')) this.#zoomMap(a);
    if (a === 'chat') { if (this.local && PAUSE.chat) this.pause(); this.chat.open(); }
    if (a === 'place') this.#rightClick(false);
    if (a === 'placeRepeat') this.#rightClick(true);
    if (a === 'pick') this.#pickBlock();
    if (a === 'hit') this.#hitPlayer();
    if (a === 'inventory') { if (this.local && PAUSE.inventory) this.pause(); this.#openInventory(); }
    if (a === 'drop' || a === 'dropAll') this.#invAct({ op: 'drop', slot: this.selected, all: a === 'dropAll' });
    if (a === 'slotNext') this.#select((this.selected + 1) % BAR);
    if (a === 'slotPrev') this.#select((this.selected + BAR - 1) % BAR);
    if (a.startsWith('slot:')) this.#select(Number(a.slice(5)));
  }

  // Мини-карта: показать или убрать, ближе и дальше (выбор сохраняется в настройках)
  #setMap(patch) {
    if (patch.minimap === 'off') this.lastMap = this.settings.minimap;
    if (this.ui.changeSettings) this.ui.changeSettings(patch);
    else this.applySettings({ ...this.settings, ...patch });
  }

  #zoomMap(a) {
    if (this.settings.minimap === 'off') return;
    const z = this.settings.minimapZoom, last = ZOOMS.length - 1;
    const next = a === 'mapZoomIn' ? Math.max(0, z - 1) : a === 'mapZoomOut' ? Math.min(last, z + 1) : (z + 1) % ZOOMS.length;
    if (next !== z) this.#setMap({ minimapZoom: next });
  }

  #mapState() {
    const { x, y, z } = this.player.pos, bx = Math.floor(x), by = Math.floor(y), bz = Math.floor(z);
    if (this.mapBiomeAt !== `${bx},${bz}`) {
      this.mapBiomeAt = `${bx},${bz}`;
      this.mapBiome = BIOME_NAMES[this.world.gen.column(bx, bz).biome];
    }
    // Под землёй: небо не светит, а поверхность заметно выше головы
    const top = this.minimap.store.get(bx >> 4, bz >> 4)?.h[((bz & 15) << 4) | (bx & 15)] ?? 0;
    const covered = top > by + 4 && this.world.getLight(bx, by + 1, bz) === 0;
    const at = (list) => [...list.values()].map((m) => m.pos ?? m);
    return {
      x, y, z, yaw: this.player.yaw, time: this.time, dayLength: this.dayLength, covered, biome: this.mapBiome,
      light: Math.max(0, Math.min(1, 0.5 + Math.sin((this.time / this.dayLength) * Math.PI * 2) * 2.5)),
      graves: at(this.graves.list), players: at(this.remote.list), sheep: at(this.sheepView.list), enemies: at(new Map([...this.enemies.list].filter(([, m]) => m.hp && m.state !== 'Bones'))),
    };
  }

  // Игроки для облаков (свой и чужие): кто на высоте облаков, раздвигает их
  #cloudPlayers() {
    const p = this.player.pos;
    const out = [{ id: this.myId, x: p.x, y: p.y, z: p.z }];
    for (const [id, r] of this.remote.list) out.push({ id, x: r.pos.x, y: r.pos.y, z: r.pos.z });
    return out;
  }

  applySettings(s) {
    this.settings = s;
    this.cloudMode = s.clouds;
    this.fpsLimit = s.fps;
    this.graphics?.setMode(s.graphics);
    this.#setRadius(s.radius);
    if (this.input) this.input.sens = s.sensitivity;
    this.minimap?.setMode(s.minimap, s.minimapZoom);
  }

  #updateFov(dt) {
    const speed = this.paused ? SPEED.walk : (this.player.targetSpeed ?? SPEED.walk) / this.player.pace;
    const target = sprintFovTarget({ baseFov: this.fovBase, speed, effect: (this.settings.speedEffect ?? 100) / 100 });
    const next = smoothFov(this.fovCurrent, target, dt);
    if (Math.abs(next - this.fovCurrent) > 0.001) {
      this.fovCurrent = next;
      this.camera.fov = next;
      this.camera.updateProjectionMatrix();
    }
  }

  // Дальность прорисовки: мир, туман (дальность тумана от неё), облака, дальняя плоскость камеры
  #setRadius(radius) {
    this.clouds?.setMode(this.cloudMode, radius);
    this.world.setRenderRadius(radius);
    this.fogFar = (radius - 0.5) * CHUNK;
    this.camera.far = radius * CHUNK + 48;
    this.camera.updateProjectionMatrix();
  }

  // --- Камера, небо, туман ---

  // dt = 0 — сразу на место (вход в мир); иначе глаза догоняют рост за ≈0.1 с, не завися от FPS
  #syncCamera(dt = 0) {
    const p = this.player;
    const target = eyeHeight(p.crouch);
    this.eyeH += (target - this.eyeH) * (dt ? 1 - Math.exp(-dt * EYE_RATE) : 1);
    p.stepLift=(p.stepLift||0)*Math.exp(-dt*14);
    const eye = this.aimEye.set(p.pos.x, p.pos.y + this.eyeH - p.stepLift, p.pos.z);
    this.view.place(dt, eye, p.yaw, p.pitch, this.home?.lastBed || this.waking ? FIRST : this.view.mode); // в кровати — из глаз
    this.waking?.place(this.camera, p.pos, this.eyeH, p.yaw);
    this.#climbView(dt);
    if (this.home?.lastBed) {
      const [, x, y, z, d] = this.home.lastBed;
      const t = this.rest = (this.rest || 0) + (Number(this.home.sleeping) - (this.rest || 0)) * (1 - Math.exp(-dt * 6));
      const c = this.camera.position;
      c.x += (x + .5 - c.x) * t;
      c.y += (y + .86 - c.y) * t;
      c.z += (z + .5 - c.z) * t;
      const angle = Math.PI - d * Math.PI / 2 - p.yaw;
      this.camera.rotation.set(p.pitch + (.33 - p.pitch) * t, p.yaw + Math.atan2(Math.sin(angle), Math.cos(angle)) * t, 0);
      if (!this.home.sleeping && t < .001) this.home.lastBed = null;
    }
    this.camera.updateMatrixWorld(); // ники и подписи этого кадра ставятся по ней
    document.body.classList.toggle('third-person', this.view.third);
  }

  // Лезет на уступ: взгляд чуть кивает, а ладони (их рисует tool-view.js) лежат на самой кромке — у рук своя камера
  // с другим углом обзора. Чем выше глаза над краем, тем глубже ладони, и из кадра вниз они не выпадают
  #climbView(dt) {
    const c = this.player.climb, cam = this.camera, tools = this.tools, smooth = THREE.MathUtils.smoothstep;
    const done = c ? Math.min(1, c.t / (c.hang + c.time)) : 0;
    this.nod = (this.nod ?? 0) + (Math.sin(Math.PI * done) - (this.nod ?? 0)) * (1 - Math.exp(-dt * 16));
    if (!this.view.third && this.nod > 1e-3) {
      cam.rotation.x -= 0.1 * this.nod;
      cam.rotation.z = 0.025 * this.nod;
    }
    tools.climbing = !!c && done < 0.8 && !this.view.third && c.top - c.from > 0.6; // под конец руки уже отпускают край
    if (!tools.climbing) return;
    cam.updateMatrixWorld();
    const half = Math.tan(THREE.MathUtils.degToRad(tools.camera.fov / 2)), zoom = half / Math.tan(THREE.MathUtils.degToRad(cam.fov / 2));
    const depth = 0.36 * smooth(cam.position.y - c.top, -0.1, 0.5);
    c.hands.forEach((h, i) => {
      const v = tools.palms[i].set(h.x + c.dx * depth, h.y + 0.04, h.z + c.dz * depth).applyMatrix4(cam.matrixWorldInverse);
      v.z = Math.min(v.z, -0.3);
      v.x *= zoom;
      v.y = Math.max(v.y * zoom, 0.74 * half * v.z);
      if (v.z > -0.62) v.multiplyScalar(-0.62 / v.z); // вплотную руки закрыли бы пол-экрана: место в кадре то же, а сами дальше
    });
  }

  // Свет на руке и предмете; светящиеся предметы в руках — свой и чужие — освещают блоки, животных и врагов вокруг
  #handLight(dt) {
    const p = this.player.pos, g = this.graphics, own = this.handLight.glow, others = [];
    for (const r of this.remote.list.values()) {
      r.glow.update(dt, brightest(r.item, r.avatar.worn[0]), r.pos.x, r.pos.y + 1.25, r.pos.z);
      if (r.glow.level) others.push(r.glow);
    }
    others.sort((a, b) => a.pos.distanceToSquared(p) - b.pos.distanceToSquared(p));
    others.length = Math.min(others.length, HELD_LIGHTS - 1);
    this.glows = [own, ...others];
    const light = this.handLight.update(dt, {
      world: this.world, base: g.light, sky: g.skyLevel, flicker: g.u.kFlicker.value, others,
      x: p.x, y: p.y + this.eyeH, z: p.z, item: this.respawning || this.home.sleeping ? null : brightest(this.#held(), gearOf(this.inv).light),
    });
    g.setHeldLights(this.glows);
    // Картинка в руке, пока пьёшь, ешь или работаешь ведром, темнеет так же
    if (this.dom.hand.matches('.up,.snack,.swing'))
      this.dom.handLight.setAttribute('values', `${light.r} 0 0 0 0 0 ${light.g} 0 0 0 0 0 ${light.b} 0 0 0 0 0 1 0`);
  }

  // Своя модель: видна только в третьем лице, движется и держит предмет, как у других игроков
  #ownModel(dt) {
    const p = this.player;
    this.me.avatar.setLight(this.handLight.color);
    this.me.update(dt, {
      pos: p.pos, lift: p.stepLift, yaw: p.yaw, pitch: p.pitch, crouch: p.crouch && !p.fly, climb: p.climb ? p.climb.top - p.pos.y : null, item: this.#held(), worn: wornItems(this.inv),
      act: this.dom.hand.matches('.up,.snack') ? 'drink' : null, visible: this.view.body && !this.respawning,
    });
  }

  // Небо, туман и свет по времени суток, облачности и ветру (graphics.js); свет — один для блоков и игроков
  #environment(dt) {
    const c = this.camera.position;
    const under = liquidContainsPoint(this.blockAt, c.x, c.y, c.z);
    const t = worldClock(this.day, this.time);
    const model = this.clouds.field.sky;
    const wind = this.skyState ? model.wind(this.skyState, t) : null;
    this.ambientParticles.tick(dt, this.camera, this.lightAtFn, this.time / this.dayLength, this.season.rain, under, wind, this.isTouch);
    if (wind) this.campfx.setWind(wind[0], wind[1]); // дым костров сносит ветром
    const light = this.graphics.update({
      dt, phase: this.time / this.dayLength, under, fogFar: this.fogFar*(1-.32*this.season.rain),
      cover: this.season.cover(this.skyState ? model.cover(this.skyState, t) : 0.3),
      wind,
    });
    const u = this.graphics.u;
    if (this.graphics.fancy && u) {
      u.kZenith.value.multiplyScalar(1 - .73*this.season.rain + this.season.flash);
      u.kHorizon.value.multiplyScalar(1 - .54*this.season.rain + this.season.flash);
      u.kSunVis.value *= 1 - this.season.rain;
    }
    this.caveView.update(dt,c,under);light.multiplyScalar(1-.18*this.season.rain+this.season.flash);this.world.setLight(light);
    const sky = this.graphics.skyLevel;
    if (sky === null) {
      // Без шейдеров: один свет на всё (как раньше)
      this.falling.setLight(light);
      this.remote.setLight(light);
      this.dropped.setLight(light);
      return;
    }
    // Уровни света: падающие блоки, предметы и игроки — по свету места, где они (небо и костры; update и тут)
    const open = this.tmpLight.copy(light).multiplyScalar(this.graphics.openBright);
    this.remote.setLight(open);
    for (const r of this.remote.list.values()) r.avatar.setLight(this.#lightAt(r.pos.x, r.pos.y + 1.4, r.pos.z));
  }

  // --- Здоровье: кактус колется ---

  #health(dt) {
    const p = this.player;
    this.hurtT += dt;
    const submerged = liquidContainsPoint(this.blockAt, p.pos.x, p.pos.y + eyeHeight(p.crouch), p.pos.z);
    const wet = liquidContainsPoint(this.blockAt, p.pos.x, p.pos.y + 0.1, p.pos.z)
      || liquidContainsPoint(this.blockAt, p.pos.x, p.pos.y + p.height * 0.55, p.pos.z);
    const gear = gearOf(this.inv);
    const fireContact = (!gear.fireproof && p.touchingModel(CAMPFIRE_LIT))||[.05,.8,1.4].some(d=>isLava(this.blockAt(Math.floor(p.pos.x),Math.floor(p.pos.y+d),Math.floor(p.pos.z))));
    const burn = stepBurn(this.burnState, dt, !!fireContact, wet, fireRules(gear, SURVIVAL.fire));
    if (this.dom.burn) this.dom.burn.hidden = !burn.burning;
    if (burn.extinguished) {
      this.sounds?.play('fizzle');
      this.campfx.emit('steam', p.pos.x, p.pos.y + 0.6, p.pos.z, 3);
    }
    for (const amount of burn.hits) {
      if (this.respawning) break;
      this.#damage(amount, 'Вы сгорели');
    }
    const bubblesBefore = airBubbles(this.airState);
    const drownDamage = stepAir(this.airState, dt, submerged);
    const bubblesAfter = airBubbles(this.airState);
    for (let i = bubblesAfter; i < bubblesBefore; i++) this.sounds?.play('airPop', 0.45);
    if (submerged) {
      this.airBubbleT += dt;
      if (this.airBubbleT >= SURVIVAL.air.bubbleEvery) {
        this.airBubbleT %= SURVIVAL.air.bubbleEvery;
        this.campfx.emit('bubble', p.pos.x + (Math.random() - 0.5) * 0.2, p.pos.y + eyeHeight(p.crouch), p.pos.z + (Math.random() - 0.5) * 0.2);
      }
    } else this.airBubbleT = 0;
    this.#renderAir();
    for (const hit of drownDamage) {
      if (this.respawning) break;
      this.#damage(hit.amount, 'Вы утонули');
    }
    const cactus = p.touching(CACTUS);
    if (cactus) {
      this.cactusT += dt;
      if (this.cactusT >= CACTUS_DAMAGE_EVERY || this.hurtT > 1) {
        this.cactusT = 0;
        this.#damage(1);
        // Отталкивает от кактуса
        const dx = p.pos.x - (cactus.x + 0.5), dz = p.pos.z - (cactus.z + 0.5);
        const len = Math.hypot(dx, dz) || 1;
        p.climb = null;
        p.vel.x += (dx / len) * CACTUS_KNOCKBACK;
        p.vel.z += (dz / len) * CACTUS_KNOCKBACK;
        if (p.onGround) p.vel.y = 3.5;
      }
    } else {
      this.cactusT = 0;
    }
    // Лечение: 1 единица в 4 с, если 5 с без урона; при жажде медленнее, на нуле — нет (use-logic.js)
    const n = this.needs;
    const hp = this.player.hungry?this.hp:regenStep(this.regen, dt, this.hp, { max: MAX_HP, sinceHurt: this.hurtT, thirst: n.th, active: n.on });
    if (hp !== this.hp) {
      this.hp = hp;
      this.#hpChanged();
    }
  }

  // Приземление: с 4 блоков — больно. В творческом режиме и на сене — нет
  #landing() {
    const p = this.player, n = fallDamage(p.fell);
    p.fell = 0;
    if (!n || this.respawning || this.mode === 'creative') return;
    if (F[this.world.getBlock(Math.floor(p.pos.x), Math.floor(p.pos.y - 0.1), Math.floor(p.pos.z))]?.item === 'hay') return;
    this.#damage(n, 'Вы разбились');
  }

  // Здоровье изменилось: сердца и (не чаще ~2 раз в секунду) — серверу, он его запоминает
  #hpChanged(now = false) {
    this.#renderHearts();
    this.hpSync.set(this.hp, now);
  }

  // Урон от жажды или отравления (решает сервер): не убивает — не ниже floor
  #harm(m) {
    if (this.respawning || this.hp <= m.floor) return;
    if(m.cause==='hunger'){this.#damage(m.amount,'Вы умерли от голода');return}
    this.hp = applyHarm(this.hp, m.amount, m.floor);
    this.hurtT = 0;
    this.sounds?.play('hurt');
    this.#hurtFlash(m.cause === 'poison');
    this.#hpChanged();
  }

  // Вспышка по краям экрана: красная — урон, зелёная — от отравления
  #hurtFlash(poison = false, fire = false) {
    const el = this.dom.hurt;
    el.classList.remove('flash');
    el.classList.toggle('poison', poison);
    el.classList.toggle('fire', fire);
    void el.offsetWidth;
    el.classList.add('flash');
    this.me.flash();
  }

  // Звуки игрока: шаги по материалу, прыжок, приземление, вода
  #playerSounds(dt, moved, wasGround, wasWater, vyBefore) {
    const s = this.sounds, p = this.player;
    if (!s) return;
    if (p.jumped) {
      p.jumped = false;
      s.play('jump');
    }
    // Схватился за край — хлопок ладоней по материалу, влез — шаг на край
    if (p.grabbed) {
      p.grabbed = false;
      const surface = stepSound(p.climb?.block);
      s.play('catch', .5);
      if (surface) s.play(surface, .8);
    }
    if (p.mounted) {
      const surface = stepSound(p.mounted);
      p.mounted = 0;
      if (surface) s.play(surface, .7 * gearOf(this.inv).noise);
    }
    if (p.onGround&&!wasGround&&vyBefore<-10&&F[this.world.getBlock(Math.floor(p.pos.x),Math.floor(p.pos.y-.1),Math.floor(p.pos.z))]?.item==='hay'){p.vel.y=Math.min(3,-vyBefore*.15);s.play('step:grass');return}
    if (p.onGround && !wasGround && !p.inWater && !p.fly && vyBefore < -3) {
      const surface = stepSound(this.world.getBlock(Math.floor(p.pos.x), Math.floor(p.pos.y - .05), Math.floor(p.pos.z)));
      if (surface) s.play(surface, Math.min(1, -vyBefore / 9) * (p.crouch ? .46 : 1));
      if (vyBefore < -9) s.play('land', Math.min(1, -vyBefore / 20));
    }
    if (p.inWater && !wasWater) s.play('splash');
    if (p.inWater && moved > 0.01) {
      this.swimT += dt;
      if (this.swimT > 0.6) {
        this.swimT = 0;
        s.play('swim');
      }
    }
    const step = this.steps.update(moved, { onGround: p.onGround, flying: p.fly, inWater: p.inWater, sneaking: p.crouch });
    if (step) {
      const under = this.world.getBlock(Math.floor(p.pos.x), Math.floor(p.pos.y - 0.05), Math.floor(p.pos.z));
      const name = stepSound(under);
      if (name) s.play(name, step.volume * gearOf(this.inv).noise);
    }
  }

  // Изменение блока, которое сделал кто-то другой (не своё неподтверждённое): звук с затуханием по расстоянию
  #remoteBlockSound(x, y, z, before, after) {
    if (!this.sounds || before < 0 || before === after) return;
    const c = this.camera.position;
    const distance = Math.hypot(x + 0.5 - c.x, y + 0.5 - c.y, z + 0.5 - c.z);
    const gain = distanceGain(distance);
    if (!gain) return;
    if(HOME[before]?.item&&HOME[before].item===HOME[after]?.item)return;
    const pan = soundPan(this.camera, x+.5, y+.5, z+.5);
    const level = this.sounds.indoor && distance > 4 ? gain * .33 : gain;
    if (isCampfire(before) && isCampfire(after)) return; // костёр зажёгся или погас — это не постройка (звуки у campfx)
    const solid = (id) => id > 0 && !isLiquid(id); // не воздух и не вода
    if (solid(before) && !solid(after)) this.sounds.play(breakSound(before), level, pan);
    else if (solid(after)) this.sounds.play(placeSound(after), level, pan);
  }

  // Осыпался лист срубленного дерева: кружатся листочки, тихо шуршит (не чаще раза в 0.12 с — их падают десятки)
  #leafFell(x, y, z) {
    const c = this.camera.position, distance = Math.hypot(x + 0.5 - c.x, y + 0.5 - c.y, z + 0.5 - c.z);
    if (distance > 40) return;
    this.ambientParticles.emit('leaf', x + 0.2 + Math.random() * 0.6, y + 0.5, z + 0.2 + Math.random() * 0.6, 1);
    const now = performance.now();
    if (now - (this.leafSoundAt ?? 0) < 120) return;
    this.leafSoundAt = now;
    this.sounds?.play(stepSound(LEAVES), 0.5 * distanceGain(distance), soundPan(this.camera, x + 0.5, y + 0.5, z + 0.5));
  }

  #knockback({kx, kz}) {
    const p = this.player;
    p.climb = null; // удар сбивает с уступа
    p.vel.x += kx * PVP_KNOCKBACK;
    p.vel.z += kz * PVP_KNOCKBACK;
    if (p.onGround) p.vel.y = 3.5;
  }

  // n — урон (половинки сердца); reason — что написать при смерти; by — id игрока, нанёсшего удар
  #damage(n, reason = 'Вас заколол кактус', by = null) {
    this.sounds?.play('hurt');
    this.hp = Math.max(0, this.hp - n);
    this.hurtT = 0;
    this.#hpChanged();
    this.#hurtFlash(false, reason === 'Вы сгорели');
    if (this.hp === 0) this.#respawn(reason, by);
  }

  // Смерть: просим сервер перенести на точку появления и ждём ответа respawned (переносит только он —
  // иначе при отказе следующее движение вернуло бы игрока на место смерти)
  #respawn(reason, by = null, serverInitiated = false) {
    if (this.respawning) return;
    this.respawning = { t: 0 };
    if (this.invUI.open) this.invUI.close(); // вещи остаются на месте смерти
    this.airState = createAir();
    this.airBubbleT = 0;
    this.burnState = createBurnState();
    if (this.dom.burn) this.dom.burn.hidden = true;
    this.#renderAir();
    this.chat.add(null, `${reason}. Возрождение…`, { system: true });
    this.hp = MAX_HP;
    this.#hpChanged(true); // 10 сердец — серверу сразу
    this.useCtl.stop();
    this.player.vel.set(0, 0, 0);
    if (!serverInitiated) this.net.send(by === null ? { type: 'respawn' } : { type: 'respawn', by });
  }

  #renderHearts() {
    const el = this.dom.hearts;
    if (el.childElementCount !== MAX_HP / 2) {
      el.replaceChildren(...Array.from({ length: MAX_HP / 2 }, () => document.createElement('span')));
    }
    [...el.children].forEach((h, i) => {
      const v = this.hp - i * 2;
      h.className = v >= 2 ? 'full' : v === 1 ? 'half' : 'empty';
    });
  }

  #renderAir() {
    const el = this.dom.air;
    if (!el) return;
    const count = airBubbles(this.airState);
    if (el.childElementCount !== count) {
      el.replaceChildren(...Array.from({ length: count }, () => document.createElement('span')));
    }
    el.hidden = this.state !== 'playing' || count === 0 || count === SURVIVAL.air.bubbles;
  }

  // --- Жажда, отравление, кипячение ---

  // Сервер прислал жажду: шкала, отравление (начало — звук и подсказка)
  #onNeeds(m) {
    const n = this.needs;
    n.th = m.th;
    n.ps = m.ps;
    n.on = m.on;
    const poisoned = m.ps > 0;
    if (poisoned && !this.poisoned) {
      this.sounds?.play('poison');
      this.#flashName('Вы отравились: вода была грязной');
    }
    this.poisoned = poisoned;
    this.#renderNeeds();
  }

  // Капли (когда жажда действует — сердца уходят влево, капли справа), отравление: значок, зелёные капли,
  // зелёная кромка экрана
  #renderNeeds() {
    const n = this.needs, d = this.dom;
    const playing = this.state === 'playing';
    const on = n.on && playing;
    document.body.classList.toggle('thirst-on', on);
    if (d.thirst.hidden === on) d.thirst.hidden = !on;
    const poisoned = n.ps > 0 && playing;
    if (d.poison.hidden === poisoned) d.poison.hidden = !poisoned;
    d.poisonIcon.hidden = !poisoned;
    d.thirst.classList.toggle('poisoned', poisoned);
    const row = thirstRow(n.th);
    if (d.drops.childElementCount !== row.length) d.drops.replaceChildren(...row.map(() => document.createElement('span')));
    [...d.drops.children].forEach((s, i) => { if (s.className !== row[i]) s.className = row[i]; });
  }

  // Каждый кадр: отравление тает (сервер скажет точно, когда пройдёт), кипячение — полоска, пар, бульканье
  #survivalTick(dt) {
    this.#sweepFires(dt);
    const n = this.needs;
    if (n.ps > 0) {
      n.ps = Math.max(0, n.ps - dt);
      if (n.ps === 0) this.#renderNeeds();
    }
    const b = this.boil;
    if (!b) return;
    b.t += dt;
    b.soundT -= dt;
    b.steamT -= dt;
    if (b.soundT <= 0 && b.t < b.dur - .3) {
      b.soundT += BOIL_SOUND_EVERY;
      this.sounds?.play('boil', .52 + .48 * b.t / b.dur);
    }
    if (b.steamT <= 0) {
      b.steamT = STEAM_EVERY;
      this.campfx.emit('steam', b.x + 0.5, b.y + 0.6, b.z + 0.5);
    }
    this.#renderBoil();
  }

  // Сервер: кипячение началось (полоска на dur секунд), вскипело или сброшено (подсказка — почему)
  #onBoil(m) {
    if (m.state === 'start') {
      this.boil = { x: m.x, y: m.y, z: m.z, dur: m.dur, t: 0, soundT: 0, steamT: 0 };
      this.dom.boil.hidden = false;
      this.#renderBoil();
      return;
    }
    this.boil = null;
    this.dom.boil.hidden = true;
    if (m.state === 'done') {
      this.sounds?.play('boilDone');
      this.#flashName('Вскипело: бутылка с чистой водой');
    } else this.#flashName(boilCancelText(m.reason));
  }

  #renderBoil() {
    const b = this.boil;
    this.dom.boilFill.style.width = `${(Math.min(1, b.t / b.dur) * 100).toFixed(1)}%`;
    const left = Math.ceil(b.dur - b.t);
    const text = left > 0 ? `Кипячение… ${left} с` : 'Кипячение… почти готово';
    if (this.dom.boilText.textContent !== text) this.dom.boilText.textContent = text;
  }

  // Отравленные другие игроки: зелёные пузырьки над головой время от времени
  #remoteFx(dt) {
    const c = this.camera.position;
    for (const r of this.remote.list.values()) {
      if (!r.poison) continue;
      r.bubbleT -= dt;
      if (r.bubbleT > 0) continue;
      r.bubbleT = 0.3 + Math.random() * 0.35;
      if (r.pos.distanceTo(c) > BUBBLES_RANGE) continue;
      this.campfx.emit('bubble', r.pos.x + (Math.random() - 0.5) * 0.4, r.pos.y + 1.85 - 0.3 * r.crouch, r.pos.z + (Math.random() - 0.5) * 0.4);
    }
  }

  // --- Костры ---

  // Костёр зажёгся или погас (block, chunk, своё изменение) — campfx узнаёт только о переменах
  #fireAt(x, y, z, lit) {
    const k = `${x},${y},${z}`;
    if (lit === this.litFires.has(k)) return;
    if (lit) this.litFires.add(k);
    else this.litFires.delete(k);
    this.campfx.setFire(x, y, z, lit);
  }

  // Изменения чанка пришли целиком: горящие костры в нём — зажечь, остальные известные в нём — погасить
  #chunkFires(cx, cz, mods) {
    const lit = [];
    for (let i = 0; i < mods.length; i += 2) {
      if (mods[i + 1] !== CAMPFIRE_LIT) continue;
      const idx = mods[i];
      lit.push([cx * CHUNK + (idx & 15), idx >> 8, cz * CHUNK + ((idx >> 4) & 15)]);
    }
    const keep = new Set(lit.map((p) => p.join(',')));
    for (const k of this.litFires) {
      const [x, y, z] = k.split(',').map(Number);
      if (Math.floor(x / CHUNK) === cx && Math.floor(z / CHUNK) === cz && !keep.has(k)) this.#fireAt(x, y, z, false);
    }
    for (const [x, y, z] of lit) this.#fireAt(x, y, z, true);
  }

  // Раз в секунду: костры в выгруженных чанках забываем (вернётся чанк — придут снова)
  #sweepFires(dt) {
    this.fireSweepT += dt;
    if (this.fireSweepT < 1) return;
    this.fireSweepT = 0;
    for (const k of this.litFires) {
      const [x, y, z] = k.split(',').map(Number);
      if (this.world.getBlock(x, y, z) !== CAMPFIRE_LIT) this.#fireAt(x, y, z, false);
    }
  }

  // --- Блоки ---

  // Что на луче: блок и ближайший из живых (не дальше attack). d — расстояние до первого, Infinity — ничего
  #cast(from, dir, reach, attack) {
    const block = this.world.raycast(from, dir, reach);
    const r = { block, d: block?.distance ?? Infinity, player: null, sheep: null, enemy: null };
    let best = block ? rayBox(from, dir, block.x, block.y, block.z, block.x + 1, block.y + 1, block.z + 1) : Infinity;
    best = Math.min(best, attack);
    const found = (kind, id, d) => {
      r.player = r.sheep = r.enemy = null;
      r[kind] = id;
      r.d = best = d;
    };
    for (const [id, p] of this.remote.list) {
      const d = rayBox(from, dir, p.pos.x - HIT_W, p.pos.y, p.pos.z - HIT_W, p.pos.x + HIT_W, p.pos.y + bodyHeight(p.crouch > 0.5) + 0.05, p.pos.z + HIT_W);
      if (d < best) found('player', id, d);
    }
    const sheep = this.sheepView.pick(rayBox, from, dir, best);
    if (sheep) found('sheep', sheep.id, sheep.d);
    const enemy = this.enemies.pick(rayBox, from, dir, best);
    if (enemy) found('enemy', enemy.id, enemy.d);
    return r;
  }

  // Цель под прицелом. Достаёт и видит игрок, а не камера: луч всегда идёт из его глаз. Со спины прицел смотрит
  // не из глаз, поэтому сначала ищем, что под ним видно, и направляем луч из глаз в эту точку
  #updateTarget() {
    const p = this.player, v = this.view, held = this.#held();
    const eye = this.aimEye.set(p.pos.x, p.pos.y + this.eyeH, p.pos.z), dir = this.aimDir.copy(v.look);
    const through = (d) => { if (d > 0.3) v.aimThrough(d, dir); }; // ближе — точка у самой головы, направление случайно
    const back = v.shown === BACK, far = REACH + 1;
    this.target = this.targetPlayer = this.targetEnemy = this.targetSheep = this.aimWater = null;
    let near = Infinity;
    if (!this.paused) {
      if (back) through(Math.min(far, this.#cast(v.from, v.look, far, ATTACK_REACH + 1).d));
      const hit = this.#cast(eye, dir, REACH, ATTACK_REACH); // живой ближе блока — атака бьёт по нему, а не копает
      ({ block: this.target, player: this.targetPlayer, enemy: this.targetEnemy, sheep: this.targetSheep, d: near } = hit);
      // Вода под прицелом нужна, только когда в руке пустая бутылка или ничего (набрать, попить)
      // (или кувшинка: её кладут на воду)
      if (held === null || held === 'bottle' || held === 'bucket' || held === 'lily_pad') {
        const seen = back && this.world.raycastWater(v.from, v.look, far, held === 'bucket');
        if (seen) through(rayBox(v.from, v.look, seen.x, seen.y, seen.z, seen.x + 1, seen.y + 1, seen.z + 1));
        this.aimWater = this.world.raycastWater(eye, dir, REACH, held === 'bucket');
      }
    }
    // Спереди прицел лежит на лице игрока — показываем его, только если цель между игроком и камерой
    const hidden = v.shown === FRONT && !(near < v.dist);
    if (this.dom.crosshair.hidden !== hidden) this.dom.crosshair.hidden = hidden;
    this.highlight.visible = this.targetEnemy===null && !this.invUI.open && !this.resting && !!this.target && this.targetPlayer === null && this.targetSheep === null;
    if (this.target) {
      this.#setHighlight(this.target.block);
      this.highlight.position.set(this.target.x, this.target.y, this.target.z);
    }
  }

  #setHighlight(id) {
    if (this.highlightModel === id) return;
    for (const child of this.highlight.children) child.geometry.dispose();
    this.highlight.clear();
    const boxes = BOX_MODELS[id] ?? [{ box: [0, 0, 0, 16, 16, 16] }];
    for (const entry of boxes) {
      const b = entry.box;
      const sx = (b[3] - b[0]) / 16 + 0.004, sy = (b[4] - b[1]) / 16 + 0.004, sz = (b[5] - b[2]) / 16 + 0.004;
      const line = new THREE.LineSegments(new THREE.EdgesGeometry(new THREE.BoxGeometry(sx, sy, sz)), this.highlightMaterial);
      line.position.set((b[0] + b[3]) / 32, (b[1] + b[4]) / 32, (b[2] + b[5]) / 32);
      this.highlight.add(line);
    }
    this.highlightModel = id;
  }

  // Свой скин — остальным игрокам. Серверы до 1.14.0 его не понимают (нет welcome.skins)
  #sendSkin(welcome) {
    this.gestures = welcome.gestures;
    if (welcome.skins && this.skin) this.net.send({ type: 'skin', data: this.skin.data });
  }

  // Удар по игроку под прицелом (решает сервер; урон, отбрасывание и вспышка придут от него)
  #swing(place = false) {
    if (!place && this.tools.gesture.t < 0.68 && !this.tools.gesture.place) return;
    this.tools.gesture.start(this.#held(), place);
    this.me.swing(this.#held(), place);
    if (!place && this.gestures) this.net.send({ type: 'swing', slot: this.selected });
  }

  #hitPlayer() {
    if (this.paused || this.respawning || this.invUI.open || this.home.sleeping || this.player.climb) return;
    if (this.attackCooldown > 0) return;
    const miss = this.targetEnemy === null && this.targetPlayer === null && this.targetSheep === null;
    if (miss && this.tools.strike < 1) return;
    // Топором по блоку рубим (#mine), отдельный взмах — только по врагу и по воздуху
    const chop = miss && likeStone(this.#held()) === 'stone_axe' && this.target && Number.isFinite(breakTime(this.target.block, this.#held()));
    this.#swing();
    if (!chop) {
      this.tools.attack(this.#held(), this.selected);
      if (!miss || !this.target) this.sounds?.play('swing', miss ? .58 : .85);
    }
    if (miss) return;
    this.attackCooldown = ATTACK_EVERY;
    if(this.targetEnemy!==null)this.net.send({type:'hitEnemy',id:this.targetEnemy,slot:this.selected});
    else if (this.targetSheep !== null) this.net.send({ type: 'hitSheep', id: this.targetSheep, slot: this.selected });
    else this.net.send({ type: 'attack', id: this.targetPlayer, slot: this.selected });
  }

  // Добыча: пока зажата атака (или палец) на одном блоке, копится прогресс — время зависит от блока и
  // предмета в руке (items.js: breakTime). Сервер получает начало (dig) и проверяет, что прошло достаточно.
  // В творческом режиме — мгновенно, с повтором раз в 0.25 с, как раньше.
  #mine(dt) {
    this.digCooldown = Math.max(0, this.digCooldown - dt);
    const t = this.target;
    if (!this.input.attack || !t || this.paused || this.respawning || this.invUI.open || this.player.climb || this.targetEnemy!==null || this.targetPlayer !== null || this.targetSheep !== null) {
      if (this.dig) this.#stopDig();
      return;
    }
    const key = `${t.x},${t.y},${t.z}`;
    if (!this.dig || this.dig.key !== key) {
      this.dig = { key, x: t.x, y: t.y, z: t.z, p: 0, hit: 0 };
      this.cracks.show(0, 0, 0, null);
      if (this.mode === 'survival') this.net.send({ type: 'dig', x: t.x, y: t.y, z: t.z });
    }
    const d = this.dig;
    if (this.mode === 'creative') {
      if (this.digCooldown <= 0) {
        this.#swing();
        this.tools.minePose(1, true);
        this.#breakBlock(d);
        this.digCooldown = 0.25;
      }
      return;
    }
    const need = breakTime(t.block, this.#held());
    if (!Number.isFinite(need) || this.digCooldown > 0) return;
    // У кирки, топора и лопаты последний удар совпадает с разрушением блока.
    const beat = MINE_BEAT[likeStone(this.#held())];
    const interval = beat ? need / Math.max(1, Math.round(need / beat)) : 0.24;
    if (!d.p || d.hit + dt >= interval) this.#swing();
    const first = d.p * need < interval;
    d.p += dt / need;
    d.hit += dt;
    if (beat) this.tools.minePose(d.p >= 1 ? 1 : d.hit / interval, first);
    if (d.hit >= interval) {
      d.hit = beat ? d.hit - interval : 0;
      this.sounds?.play(hitSound(t.block), 0.7); // стук по блоку
    }
    this.cracks.show(d.x, d.y, d.z, Math.min(d.p, 0.999));
    if (d.p >= 1) {
      this.#breakBlock(d);
      this.digCooldown = 0.15;
    }
  }

  #stopDig() {
    this.dig = null;
    this.cracks.show(0, 0, 0, null);
  }

  #held() {
    return this.inv.slots[this.selected]?.id ?? null;
  }

  #breakBlock(d) {
    const block = this.world.getBlock(d.x, d.y, d.z);
    this.#stopDig();
    if (block <= AIR || block === BEDROCK || isLava(block) || isLiquid(block)) return;
    if(HOME[block])this.home.burst(d.x,d.y,d.z);
    this.sounds?.play(breakSound(block));
    // Износ инструмента — сразу у себя (сервер сделает то же); сломался — звук
    const had = this.inv.slots[this.selected];
    const seq = this.#invLocal({ op: 'wear', slot: this.selected });
    if (had && ITEMS[had.id]?.tool && !this.inv.slots[this.selected]) {
      this.sounds?.play('toolBreak');
      this.#flashName(`${ITEMS[had.id].title} сломалась`.replace('топор сломалась', 'топор сломался'));
    }
    const replacement = leftAfter(block, this.world.getBlock(d.x, d.y + 1, d.z), this.world.getBlock(d.x, d.y - 1, d.z));
    this.#setBlock(d.x, d.y, d.z, replacement, AIR, { slot: this.selected, seq });
  }

  // Взаимодействие (касание на телефоне): по предмету в руке и цели — набрать воду, подбросить топливо, кипятить или,
  // как раньше, поставить блок; пить — удержанием (#useHold). repeat — повтор удержания: только постановка
  #rightClick(repeat) {
    if(!repeat)this.farmUse=false;
    const t=this.target;
    if(this.paused||this.invUI.open||this.home.sleeping||this.respawning||this.player.climb)return; // лезет — руки заняты
    const slot=this.selected,item=this.#held(),b=t?.block,f=F[b];
    if(this.targetEnemy!==null){if(this.isTouch)this.#hitPlayer();return}
    const farm=(op,q=t)=>{this.farmUse=true;if(!repeat&&['bucket','water_bucket','egg','wheat','seeds'].includes(item))this.season.swing(item);if(!repeat)this.net.send({type:'farm',slot,op,id:this.targetSheep,x:q?.x,y:q?.y,z:q?.z});return true};
    if(this.targetSheep!==null&&['bucket','wheat','seeds'].includes(item))return farm('animal');
    if(item==='bucket'&&this.aimWater)return farm('fill',this.aimWater);
    if(item==='egg'&&!this.input.sneak)return farm('throw');
    if(t&&this.targetSheep===null&&this.targetPlayer===null){
      if(item?.endsWith('_hoe')){
        if(!repeat){this.tools.till(item,slot);this.me.swing(item)}
        return farm('till')
      }
      if(item==='iron_bucket'&&b===C.lava)return farm('fill')
      if(item==='lava_bucket')return farm('pour',{x:t.x+t.nx,y:t.y+t.ny,z:t.z+t.nz})
      if(item==='water_bucket')return farm('pour',f?.soil||b===CAMPFIRE_LIT||HOME[b]?.slab||f?.plant||HOME[b]?.torch?t:{x:t.x+t.nx,y:t.y+t.ny,z:t.z+t.nz});
      if(!this.input.sneak&&(b===FURNACE||f?.item==='barrel')){
        if(!repeat)this.net.send({type:'home',x:t.x,y:t.y,z:t.z});return
      }
      if(!this.input.sneak&&(f?.crop||['pot','composter','trough'].includes(f?.item)||(f?.soil&&Object.values(crops).some(a=>a[1]===item))||(b===CAMPFIRE_LIT&&cook[item]&&!item.endsWith('_ore')&&!SAND_KIND[blockOfItem(item)])))return farm('use');
    }
    if(this.targetSheep!==null&&this.#held()==='shears'){
      if(!repeat)this.net.send({type:'shear',id:this.targetSheep,slot:this.selected});return;
    }
    if(t&&this.targetSheep===null&&this.targetPlayer===null&&['chest','door','gate','bed'].includes(HOME[t.block]?.item)&&!(this.input.sneak&&blockOfItem(this.#held())!==undefined)){
      if(!repeat)this.net.send({type:'home',x:t.x,y:t.y,z:t.z});return;
    }
    if ((this.targetEnemy!==null || this.targetPlayer !== null || this.targetSheep !== null) && this.isTouch) {
      if (!repeat) this.#hitPlayer(); // телефон: касание по игроку или овце — удар
      return;
    }
    this.useCtl.press(this.#useCtx(), repeat);
  }

  #useCtx() {
    return { held: this.#held(), slot: this.selected, target: this.target, water: this.aimWater };
  }

  // Каждый кадр: удержание взаимодействия (кнопки «Пить») — пить из бутылки или глотками из воды
  #useHold(dt) {
    const holding = this.input.use && this.state === 'playing' && !this.paused && !this.respawning && !this.invUI.open && !this.chat.isOpen;
    const food=goods[this.#held()]?.[1];
    if(!holding)this.farmUse=false;
    this.season.eat(dt,holding&&food&&!this.farmUse&&!this.home.sleeping,this.#held());
    if(this.isTouch)this.dom.drinkBtn.textContent=food&&this.#held()!=='milk'?'Есть':'Пить';
    this.useCtl.hold(dt, holding&&!food ? this.#useCtx() : null);
    if (!this.isTouch) return;
    // Телефон: «Пить» — когда есть что пить (пока палец на кнопке — не прячем, иначе она «потеряет» палец)
    const kind = chooseUse(this.#held(), this.target, this.aimWater).kind;
    const show = !!food||this.input.use || kind === 'drink' || kind === 'sip';
    if (this.dom.drinkBtn.hidden === show) this.dom.drinkBtn.hidden = !show;
  }

  // Ушло на сервер «набрать воду / подбросить топливо / кипятить»: звук и частицы сразу (что вышло — скажет сервер)
  #used(c) {
    if (c.kind === 'fill') {
      this.sounds?.play('fill');
      this.campfx.emit('drop', c.x + 0.5, c.y + 0.9, c.z + 0.5, 4);
    } else if (c.kind === 'fuel') {
      if (c.block === CAMPFIRE) this.sounds?.play('ignite'); // разжигаем
      else {
        this.sounds?.play(placeSound(PLANKS)); // подбросили в горящий
        this.campfx.emit('flame', c.x + 0.5, c.y + 0.5, c.z + 0.5, 3);
      }
    }
  }

  // Глоток из воды: звук и брызги над водой
  #sipFx(x, y, z) {
    this.sounds?.play('sip');
    this.campfx.emit('drop', x + 0.5, y + 0.9, z + 0.5, 3);
  }

  // Предмет в руке у правого нижнего края: пьёт — поднимается ко рту и наклоняется (CSS), нет — уходит вниз
  #drinkAnim(on) {
    const el = this.dom.hand;
    el.classList.remove('up');
    const url = on ? itemIcon(this.#held(), 128) : '';
    if (!url) return;
    if (this.dom.handImg.getAttribute('src') !== url) this.dom.handImg.src = url;
    el.style.setProperty('--drink', `${SURVIVAL.drink.holdTime}s`);
    void el.offsetWidth; // анимация — с начала
    el.classList.add('up');
  }

  #placeBlock() {
    let t = this.target, id = blockOfItem(this.#held());
    if (id === LAND.lily_pad && this.aimWater) t = { ...this.aimWater, nx: 0, ny: 1, nz: 0 }; // сверху на воду
    if (!t) return;
    if (id === C.roots) id = rootsFor(t.nx, t.ny, t.nz) ?? id;
    const h=HOME[id],old=HOME[t.block];
    const merge=h?.slab&&old?.item===h.item&&t.ny===(old.up?-1:1);
    const x=t.x+(merge?0:t.nx), y=t.y+(merge?0:t.ny), z=t.z+(merge?0:t.nz);
    if (id === undefined) return; // в руке не блок (или пусто)
    if (y < 1 || y >= HEIGHT) return;
    const cur = this.world.getBlock(x, y, z);
    if(h){
      if(!merge&&cur!==AIR&&!isLiquid(cur)&&!(h.slab&&HOME[cur]?.item===h.item))return;
      if(h.torch&&t.ny===-1)return;
      const wall=DIR.findIndex(([dx,dz])=>dx===-t.nx&&dz===-t.nz);
      const up=t.ny<0||(!t.ny&&t.hitY>.5);
      this.#swing(true);
      const seq=this.#invLocal({op:'use',slot:this.selected});
      this.net.send({type:'set',x,y,z,b:h.item,slot:this.selected,seq,wall,up});return;
    }
    if (cur !== AIR && !isLiquid(cur)) return;
    if (this.player.intersects(x, y, z)) return;
    const below = this.world.getBlock(x, y - 1, z);
    if (id === CACTUS && !SAND_KIND[below] && below !== CACTUS) {
      this.#flashName('Кактус растёт только на песке');
      return;
    }
    if (F[id]?.plant && !plantHolds(id, below)) {
      this.#flashName(id === LAND.lily_pad ? 'Кувшинку кладут на воду' : 'Растению нужна земля');
      return;
    }
    if (isRoots(id) && !rootsHeld(id, this.blockAt, x, y, z)) {
      this.#flashName('Корешкам нужен целый блок');
      return;
    }
    this.#swing(true);
    this.sounds?.play(placeSound(id));
    const seq = this.#invLocal({ op: 'use', slot: this.selected });
    const shown = id === CAMPFIRE && isLiquid(cur) ? CAMPFIRE_WET : id;
    this.#setBlock(x, y, z, shown, id, { slot: this.selected, seq });
  }

  // «Взять блок»: такой есть на панели — выбрать его; в творческом режиме — взять в руку
  #pickBlock() {
    const item = itemOfBlock(this.target?.block);
    if (!item) return;
    const have = this.inv.slots.slice(0, BAR).findIndex((st) => st?.id === item);
    if (have >= 0) this.#select(have);
    else if (this.mode === 'creative') {
      this.#invAct({ op: 'creativeSet', slot: this.selected, id: item });
      this.#select(this.selected);
    }
  }

  // Показываем сразу; сервер подтвердит или вернёт как было. extra — slot и seq (инвентарь)
  #setBlock(x, y, z, shown, requested, extra = {}) {
    this.pending.mark(this.world, x, y, z);
    if (shown !== CAMPFIRE_LIT) this.#fireAt(x, y, z, false); // сломал горящий костёр — огонь гаснет сразу
    this.world.setBlock(x, y, z, shown, { urgent: true }); // свой блок — модель пересобирается сразу
    this.net.send({ type: 'set', x, y, z, b: BLOCKS[requested].name, ...extra });
  }

  // --- Инвентарь ---
  // Каждое своё действие применяется сразу и запоминается с номером seq. Сервер присылает инвентарь
  // с номером последнего учтённого действия (ack): берём его и заново применяем то, что он ещё не видел.

  #invLocal(a) {
    if(this.mode==='creative'&&(a.op==='use'||a.op==='wear'))return undefined;
    a.seq = ++this.invSeq;
    applyInv(this.inv, { ...a }, this.mode === 'creative');
    this.invPending.push(a);
    this.#renderInventory();
    return a.seq;
  }

  // Действие из окна или клавиш: применить у себя и отправить серверу
  #invAct(a) {
    if(a.chest){this.net.send({type:'chestMove',...a,seq:++this.invSeq});this.sounds?.play('transfer');return;}
    if (a.op === 'stationCraft') {
      a.seq = ++this.invSeq;
      this.invPending.push(a);
      this.net.send({ type: 'inv', seq: a.seq, op: a.op, recipe: a.recipe, x: a.x, y: a.y, z: a.z });
      return;
    }
    const before = wornItems(this.inv), pockets = gearOf(this.inv).pockets;
    this.#invLocal(a);
    const put = wornItems(this.inv).find((id, k) => id && id !== before[k]);
    if (put) {
      this.sounds?.play(GEAR[put].sound);
      if (!this.invUI.open) this.#flashName(`${GEAR[put].title}: ${GEAR[put].hint.toLowerCase()}`);
    } else if (wornItems(this.inv).join() !== before.join()) this.sounds?.play('transfer');
    else if (pockets && !this.inv.cursor && ['click', 'shift'].includes(a.op) && a.slot === ARMOR_START + GEAR.pocket_pants.at) this.invUI.note('Освободите карманы: в рюкзаке нет места');
    const { seq, op, slot, button, id, all } = a;
    this.net.send({ type: 'inv', seq, op, slot, button, id, all });
    if (op === 'drop') this.sounds?.play('toss', 0.5);
  }

  #onInv(m) {
    const inv = unpackInventory(m);
    this.invPending = this.invPending.filter((a) => a.seq > m.ack);
    for (const a of this.invPending) applyInv(inv, { ...a }, this.mode === 'creative');
    this.inv = inv;
    this.#renderInventory();
  }

  #renderInventory() {
    this.#renderHotbar();
    this.invUI.render(this.inv);
  }

  #openInventory() {
    if (this.paused || this.chat.isOpen || this.invUI.open || this.state !== 'playing') return;
    this.input.enabled = false;
    this.input.release();
    this.input.unlock();
    this.#stopDig();
    this.dom.hotbar.hidden = true;
    this.dom.touch.hidden = true; // кнопки телефона не лезут под окно
    this.invUI.show(this.inv);
  }

  #openStation(station) {
    if (this.paused || this.chat.isOpen || this.invUI.open || this.state !== 'playing') return;
    this.input.enabled = false;
    this.input.release();
    this.input.unlock();
    this.#stopDig();
    this.dom.hotbar.hidden = true;
    this.dom.touch.hidden = true;
    this.invUI.showStation(station, this.inv);
  }

  // Окно закрыто: сетка создания и «рука» — обратно в рюкзак (что не влезло — выпадет)
  #closeInventory() {
    if(this.chestToken){this.closedToken=this.chestToken;this.net.send({type:'chestClose'});this.chestToken=null;}
    this.#invAct({ op: 'close' });
    this.dom.hotbar.hidden = false;
    this.dom.touch.hidden = !this.isTouch;
    if (this.state === 'playing' && !this.paused) {
      this.input.enabled = true;
      this.input.lock();
    }
  }

  #buildHotbar() {
    const bar = this.dom.hotbar;
    bar.replaceChildren();
    for (let i = 0; i < BAR; i++) {
      const slot = document.createElement('button');
      slot.type = 'button';
      slot.className = 'slot';
      slot.innerHTML = `<img alt=""><b></b><i class="dur"><i></i></i><span${this.isTouch ? `>${i + 1}` : ` data-keys="{slot${i + 1}:short}">`}</span>`;
      slot.addEventListener('pointerdown', (e) => {
        e.stopPropagation();
        this.#select(i);
      });
      bar.append(slot);
    }
    this.binds.fill(bar);
    this.#renderHotbar();
    this.#select(0, false);
  }

  #renderHotbar() {
    [...this.dom.hotbar.children].forEach((slot, i) => fillSlot(slot, this.inv.slots[i]));
  }

  #select(i, announce = true) {
    if (!(i >= 0 && i < BAR)) return;
    if (i !== this.selected) this.#stopDig(); // другой предмет в руке — добыча заново
    this.selected = i;
    [...this.dom.hotbar.children].forEach((s, j) => s.classList.toggle('selected', j === i));
    const st = this.inv.slots[i];
    if (announce) this.#flashName(st ? ITEMS[st.id].title : 'Пусто');
  }

  #flashName(text) {
    const el = this.dom.blockName;
    el.textContent = text;
    el.classList.remove('fade');
    void el.offsetWidth;
    el.classList.add('fade');
  }

  // --- Интерфейс ---

  // Взлёт и посадка (двойной прыжок, своя клавиша или кнопка «Полёт»). explain — сказать, что полёт не разрешён:
  // двойной прыжок часто случаен, и про него молчим
  #toggleFly(explain) {
    if (!this.player.toggleFly()) {
      if (explain && !this.isTouch) this.#flashName('Полёт не разрешён — его включает хост командой /fly');
      return;
    }
    this.#flashName(this.player.fly ? 'Полёт' : 'Посадка');
  }

  #hud(dt) {
    this.#renderAir();
    // Кнопки полёта на телефоне: «Полёт», когда разрешён; «вниз» — пока летишь
    if (this.isTouch) {
      const flyBtn = this.dom.flyBtn, downBtn = this.dom.downBtn;
      if (flyBtn.hidden === this.player.flyAllowed) flyBtn.hidden = !this.player.flyAllowed;
      if (downBtn.hidden === this.player.fly) downBtn.hidden = !this.player.fly;
    }
    const t = this.timers;
    t.hud += dt;
    const showTab = this.input.tab && !this.paused;
    if (this.dom.tablist.hidden === showTab) {
      this.dom.tablist.hidden = !showTab;
      if (showTab) this.#renderTablist();
    }
    if (t.hud < 0.25) return;
    t.hud = 0;
    const p = this.player.pos;
    const x = Math.floor(p.x), y = Math.floor(p.y), z = Math.floor(p.z);
    const hours = Math.floor(((this.time / this.dayLength) * 24 + 6) % 24);
    this.dom.info.textContent = debugLine({ x, y: y - this.world.gen.offset, z, biome: BIOME_NAMES[this.world.gen.column(x, z).biome], hour: hours,
      playerCount: this.remote.count + 1, rtt: this.net.rtt, local: this.local, fps: this.rate?.fps ?? null });
    if (this.debug) this.#renderDebug();
  }

  // Лицо ближайшей овцы (только на этом экране): name — имя (FACE_NAMES) или null — снова как присылает сервер
  #sheepFace(name, seconds = Infinity) {
    const p = this.player.pos;
    const s = this.sheepView.nearest(p.x, p.y, p.z, 16);
    if (!s) return 'Рядом нет овец (ближе 16 блоков).';
    const shown = this.sheepView.setFace(s.id, name, seconds);
    return name === null ? `Овца ${s.id}: лицо снова как у всех (${shown}).` : `Овца ${s.id}: лицо «${shown}».`;
  }

  // Музыка (game/music/имя.mp3) — громкость из настроек; путь — от этого модуля, чтобы работало и в exe, и в браузере
  #playMusic(name) {
    this.sounds?.playMusic(new URL(`../music/${name}.mp3`, import.meta.url).href)
      .catch((err) => console.warn('музыка не заиграла:', err?.message ?? err));
  }

  // Отладка анимаций: клип на ближайшей овце (только у себя). name — имя клипа; без имени — список; 'стоп' — вернуть
  #sheepAnim(name, seconds) {
    const sv = this.sheepView;
    const base = sv.clips.list.filter((c) => c.layer === 'base').map((c) => c.name);
    if (name === undefined || name === null || name === '') return `Клипы: ${base.join(', ')}. sheepAnim('имя'), sheepAnim('стоп')`;
    const p = this.player.pos;
    const s = sv.nearest(p.x, p.y, p.z, 16);
    if (!s) return 'Рядом нет овец (ближе 16 блоков).';
    const stop = ['стоп', 'stop'].includes(String(name).toLowerCase());
    const shown = sv.playClip(s.id, stop ? null : name, seconds);
    this.animWatch = { id: s.id, until: sv.clock + (stop ? 2 : (sv.animator.clip(shown)?.loop ? (seconds ?? 4) : sv.animator.clip(shown)?.duration ?? 2) + 1.5) };
    return stop ? `Овца ${s.id}: снова как у всех (${shown}).` : `Овца ${s.id}: клип «${shown}».`;
  }

  #cycleSheepAnim(reset) {
    const sv = this.sheepView;
    const p = this.player.pos;
    const s = sv.nearest(p.x, p.y, p.z, 16);
    let text;
    if (!s) text = 'Рядом нет овец (ближе 16 блоков).';
    else if (reset) text = this.#sheepAnim('стоп');
    else {
      const base = sv.clips.list.filter((c) => c.layer === 'base').map((c) => c.name);
      const cur = s.debug ? base.indexOf(s.debug.name) : -1;
      text = `${this.#sheepAnim(base[(cur + 1) % base.length])} ${this.binds.text('{sheepAnim} — дальше, {sheepAnimOff} — как у всех (видно только вам).')}`;
    }
    this.chat.add(null, text, { system: true });
  }

  // Подпись над овцей: что играет (базовый клип + верхний слой)
  #updateAnimLabel() {
    const w = this.animWatch, el = this.animLabel;
    const info = w && this.sheepView.clock < w.until ? this.sheepView.debugInfo(w.id) : null;
    if (!info) {
      if (!el.hidden) el.hidden = true;
      if (w && !info) this.animWatch = null;
      return;
    }
    const v = this.tmpLabel.set(info.pos.x, info.pos.y + 1.75, info.pos.z).project(this.camera);
    if (v.z > 1) { el.hidden = true; return; }
    el.hidden = false;
    if (el.textContent !== info.name) el.textContent = info.name;
    el.style.transform = `translate(${Math.round((v.x + 1) / 2 * innerWidth)}px, ${Math.round((1 - v.y) / 2 * innerHeight)}px) translate(-50%, -100%)`;
  }

  #cycleSheepFace(reset) {
    const p = this.player.pos;
    const s = this.sheepView.nearest(p.x, p.y, p.z, 16);
    let text;
    if (!s) text = 'Рядом нет овец (ближе 16 блоков).';
    else if (reset) text = this.#sheepFace(null);
    else {
      const next = ((s.override ?? s.shownBy ?? 0) + 1) % FACE_NAMES.length;
      text = `${this.#sheepFace(FACE_NAMES[next])} ${this.binds.text('{sheepFace} — дальше, {sheepFaceOff} — как было (видно только вам; всем — /face имя).')}`;
    }
    this.chat.add(null, text, { system: true });
  }

  toggleDebug() {
    this.debug = !this.debug;
    this.dom.debug.hidden = !this.debug;
    // Пока оверлей открыт, игра доступна из консоли (и скриптам замеров) как window.kubomir
    if (this.debug) window.kubomir = { game: this };
    else delete window.kubomir;
    if (this.debug) this.#renderDebug();
  }

  #renderDebug() {
    if(this.caveDebug.mode){this.dom.debug.textContent=this.caveDebug.text();return}
    const s = this.rate?.stats;
    if (s && s !== this.cloudStatsFor) {
      this.cloudStatsFor = s;
      this.cloudStats = this.clouds.takeStats();
    }
    const cs = this.cloudStats ?? this.clouds.stats;
    const cloudLine = this.clouds.mode === 'off' ? 'облака: выкл' : `облака: ${this.clouds.mode === 'live' ? 'живые' : 'простые'}, ${cs.cells} клеток · JS в среднем ${cs.avg.toFixed(2)} мс, худший ${cs.max.toFixed(2)} мс`;
    const q = this.world.queueStats();
    const f = (v) => (v ?? 0).toFixed(1);
    this.dom.debug.textContent = [
      s ? `FPS ${s.fps} · кадр: в среднем ${f(s.workAvg)} мс, худший ${f(s.workMax)} мс · между кадрами до ${f(s.gapMax)} мс` : 'FPS —',
      `чанков: ${q.loaded} · в очереди генерации ${q.gen} · сборки ${q.mesh}${q.workers ? ` · воркеров ${q.workers}` : ' · без воркеров'}`,
      cloudLine,
      `графика: ${this.graphics.describe()} · прогрев шейдеров ${Math.round(this.prewarmMs ?? 0)} мс`,
      this.#lightLine(),this.world.gen.caves?this.binds.text('{caves} · Пещеры'):'',
      s ? `draw calls ${s.calls} · треугольников ${s.triangles}` : '',
    ].filter(Boolean).join('\n');
  }

  // Свет в точке (для овец): оттенок времени суток × яркость уровня света места
  // Свет места (x, y, z) для игроков, овец, предметов и частиц: max(свет неба × оттенок суток, свет костров ×
  // тёплый цвет × мерцание) по каждому каналу — как в шейдере блоков. Без шейдеров — один свет на всё
  #lightAt(x, y, z) {
    const sky = this.graphics.skyLevel;
    const base = this.graphics.light;
    if (sky === null) return base;
    const bx = Math.floor(x), by = Math.floor(y), bz = Math.floor(z);
    const k = lightBrightness(this.world.getLight(bx, by, bz), sky);
    const c = this.tmpLight.copy(base).multiplyScalar(k);
    const flicker = this.graphics.u.kFlicker.value;
    brighten(c, this.graphics.u.kBlockColor.value, blockBrightness(this.world.getBlockLight(bx, by, bz)) * flicker);
    for (const g of this.glows) g.shine(c, x, y, z, flicker);
    return c;
  }

  // Отладочный экран: уровень света там, где голова игрока (0…14 днём; на экране — с учётом неба, не меньше 1)
  #lightLine() {
    const p = this.player.pos;
    const hx = Math.floor(p.x), hy = Math.floor(p.y + this.eyeH), hz = Math.floor(p.z);
    const lv = this.world.getLight(hx, hy, hz), bl = this.world.getBlockLight(hx, hy, hz);
    const sky = this.graphics.skyLevel;
    if (sky === null) return `свет: ${lv} / блоки ${bl} (уровни выключены вместе с шейдерами)`;
    return `свет: ${Math.round(effectiveLevel(lv, sky))} из 14 / блоки ${bl} (здесь днём ${lv}, небо сейчас ${sky.toFixed(1)})`;
  }

  // Список игроков: ник, пинг, хост
  #renderTablist() {
    const rows = this.playersList.map((p) => {
      const row = document.createElement('div');
      row.className = 'tab-row';
      const name = document.createElement('span');
      name.textContent = p.nick + (p.id === this.myId ? ' (вы)' : '');
      const meta = document.createElement('span');
      meta.textContent = `${p.host ? '★ хост · ' : ''}${p.ping} мс`;
      row.append(name, meta);
      return row;
    });
    const head = document.createElement('div');
    head.className = 'tab-head';
    head.textContent = `Игроки: ${this.playersList.length}${this.host ? ' · /kick Ник — выгнать' : ''}`;
    this.dom.tablist.replaceChildren(head, ...rows);
  }

  // Пауза: список игроков с кнопкой «Выгнать» (только у хоста)
  #renderPausePlayers() {
    const box = this.dom.pausePlayers;
    const players = pausePlayerList(this.playersList, this.myId, this.local);
    box.hidden = players.length === 0;
    const rows = players.map((p) => {
      const row = document.createElement('div');
      row.className = 'tab-row';
      const name = document.createElement('span');
      name.textContent = `${p.nick} · ${p.ping} мс`;
      row.append(name);
      if (this.host) {
        const kick = document.createElement('button');
        kick.type = 'button';
        kick.className = 'kick';
        kick.textContent = 'Выгнать';
        kick.addEventListener('click', () => this.net.send({ type: 'kick', nick: p.nick }));
        row.append(kick);
      }
      return row;
    });
    box.replaceChildren(...rows);
  }

  pause() {
    if (this.state !== 'playing' || this.paused || this.bench) return;
    this.chat.close();
    this.paused = true;
    if (this.local) {
      this.net.send({ type: 'pause', on: true });
      this.sounds?.ctx?.suspend?.().catch?.(() => {});
    }
    this.input.enabled = false;
    this.input.release();
    this.input.unlock();
    this.#renderPausePlayers();
    this.dom.pause.hidden = false;
  }

  resume() {
    if (!this.paused) return;
    this.paused = false;
    if (this.local) {
      this.net.send({ type: 'pause', on: false });
      this.sounds?.ctx?.resume?.().catch?.(() => {});
    }
    this.dom.pause.hidden = true;
    this.input.enabled = true;
    this.input.lock();
  }

  // Служебная строка в чате (сохранение мира и т. п.)
  notify(text) {
    if (this.state !== 'closed') this.chat.add(null, text, { system: true });
  }

  // opts: { retry } — связь не вернулась (предложить переподключиться), { restart } — упал свой сервер
  exit(message = null, opts = {}) {
    if (this.state === 'closed') return;
    this.dispose();
    this.ui.onExit(message, opts);
  }

  dispose() {
    this.state = 'closed';
    this.ac.abort();
    this.net.close();
    this.input.dispose();
    this.chat.dispose();
    this.caveView.dispose();this.falling.dispose();
    this.remote.dispose();
    this.me.dispose();
    this.view.dispose();
    this.waking?.stop();
    this.sky.dispose();
    this.world.dispose();
    this.clouds.dispose();
    this.invUI.dispose();
    this.dropped.dispose();
    this.tools.dispose();
    this.cracks.dispose();
    this.enemies.dispose();
    this.minimap.dispose();
    this.graves.dispose();
    this.sheepView.dispose();
    this.campfx.dispose();
    this.ambientParticles.dispose();
    if (window.sheepFace) delete window.sheepFace;
    if (window.sheepAnim) delete window.sheepAnim;
    this.sounds?.stopMusic?.();
    this.sounds?.ctx?.resume?.().catch?.(() => {}); // вышли из паузы в меню: звук общий для всех миров, иначе он молчал бы и дальше
    this.animLabel.remove();
    this.sheepDebug.dispose();
    this.graphics.dispose();
    this.highlight.removeFromParent();
    for (const child of this.highlight.children) child.geometry.dispose();
    this.highlightMaterial.dispose();
    for (const k of ['hud', 'hotbar', 'hearts', 'touch', 'pause', 'tablist', 'netstatus', 'debug']) this.dom[k].hidden = true;
    if (window.kubomir?.game === this) delete window.kubomir;
  }

  // --- Сеть ---

  #onMessage(m) {
    switch (m.type) {
      case 'season':case 'farmFx':case 'roast':case 'egg':this.season.message(m);break;
      case 'chest':
        if (m.token <= this.closedToken) break;
        if(!this.invUI.chest){
          if(this.paused||this.invUI.open||this.chat.isOpen||this.state!=='playing'){this.net.send({type:'chestClose'});break;}
          this.input.enabled=false;this.input.release();this.input.unlock();this.#stopDig();
          this.dom.hotbar.hidden=this.dom.touch.hidden=true;
        }
        this.chestToken=m.token;this.invUI.showChest(m,this.inv);break;
      case 'chestClose':if(this.invUI.chest)this.invUI.close();break;
      case 'homeFx':this.home.effect(m);break;
      case 'sleep':this.home.sleep(m);break;
      case 'pos':
        for (const [id, x, y, z, yaw, pitch, crouch] of m.list) if (id !== this.myId) this.remote.move(id, x, y, z, yaw, pitch, crouch);
        break;
      case 'join':
        if (m.id !== this.myId) this.remote.add(m);
        break;
      case 'skin':
        if (m.id !== this.myId) this.remote.setSkin(m.id, m.data);
        break;
      case 'leave':
        this.remote.remove(m.id);
        break;
      case 'block':
        if(isLava(this.world.getBlock(m.x,m.y,m.z))&&[C.basalt,C.obsidian,C.cobblestone,STONE].includes(m.id))this.caveView.steam(m.x,m.y,m.z)
        this.home.changed(m.x,m.y,m.z,this.world.getBlock(m.x,m.y,m.z),m.id);
        // Своё неподтверждённое изменение уже прозвучало при нажатии; чужое — звучит сейчас
        if (!this.pending.has(m.x, m.y, m.z)) this.#remoteBlockSound(m.x, m.y, m.z, this.world.getBlock(m.x, m.y, m.z), m.id);
        this.pending.confirm(m.x, m.y, m.z);
        this.falling.serverSet(m.x, m.y, m.z); // летящий сюда блок не перезапишет ответ сервера
        if (this.world.setBlock(m.x, m.y, m.z, m.id)) this.blockEvent = true;
        this.#fireAt(m.x, m.y, m.z, m.id === CAMPFIRE_LIT); // костёр зажёгся или погас
        break;
      case 'blocks':
        for (let i = 0; i < m.list.length; i += 4) {
          const [x, y, z, id] = m.list.slice(i, i + 4);
          this.pending.confirm(x, y, z);
          this.falling.serverSet(x, y, z);
          if (id === AIR && LEAF_KIND[this.world.getBlock(x, y, z)]) this.#leafFell(x, y, z);
          if (this.world.setBlock(x, y, z, id)) this.blockEvent = true;
          this.#fireAt(x, y, z, id === CAMPFIRE_LIT);
        }
        break;
      case 'obst':
        this.clouds.updateObstacles(m.list);
        break;
      case 'chunk':
        this.clouds.setChunkObstacles(m.cx, m.cz, m.obst);
        if (this.world.applyChunk(m.cx, m.cz, m.mods)) {
          this.blockEvent = true;
          this.#chunkFires(m.cx, m.cz, m.mods);
        }
        break;
      case 'fall':
        this.pending.confirm(m.x, m.y, m.z);
        this.pending.confirm(m.x, m.to, m.z);
        this.falling.add(m);
        this.blockEvent = true;
        break;
      case 'chat':
        if (m.system) this.chat.add(null, m.text, { system: true });
        else this.chat.add(m.nick, m.text, { mine: m.nick === this.nick });
        break;
      case 'players':
        this.playersList = m.list;
        if (!this.dom.tablist.hidden) this.#renderTablist();
        if (this.paused) this.#renderPausePlayers();
        break;
      case 'time':
        // Небольшое расхождение часов убираем постепенно: по ним ходят овцы, и от скачка они дёргались бы
        this.clockFix = (m.day ?? this.day) * this.dayLength + m.t - (this.day * this.dayLength + this.time);
        if (Math.abs(this.clockFix) > 2) {
          this.clockFix = 0;
          this.time = m.t;
          if (m.day !== null) this.day = m.day;
        }
        break;
      case 'paused':
        this.time = m.time;
        this.day = m.day;
        break;
      case 'respawned':
        this.respawning = null;
        this.airState = createAir();
        this.airBubbleT = 0;
        this.#renderAir();
        this.player.pos.set(m.x, m.y, m.z);
        this.player.vel.set(0, 0, 0);
        this.player.fly = false;
        this.blockEvent = true; // если точку появления застроили — вытолкнуть наверх
        break;
      case 'correct':
        // Сервер не принял движение (слишком быстро или сквозь стену) — возвращаемся
        this.player.pos.set(m.x, m.y, m.z);
        this.player.vel.set(0, 0, 0);
        break;
      case 'sky':
        this.skyState = m.sky;
        break;
      case 'fly':
        this.player.flyAllowed = m.allowed;
        if (!m.allowed) this.player.fly = false;
        this.chat.add(null, m.allowed
          ? `Хост разрешил вам полёт: ${this.isTouch ? 'кнопка «Полёт» — взлёт и посадка, ▼ — вниз' : this.binds.text('{fly} — взлёт и посадка, {sneak} — вниз')}.`
          : 'Хост запретил полёт.', { system: true });
        break;
      case 'welcome':
        if (m.reconnect) this.#resync(m);
        break;
      case 'inv':
        this.#onInv(m);
        this.useCtl.ack(m.ack); // допитая бутылка учтена — можно начинать следующую
        break;
      case 'graves': {
        const before = this.graves.list.size;
        this.graves.set(m.list);
        const g = m.fresh !== null && m.list.find((r) => r[0] === m.fresh);
        if (g) this.chat.add(null, `Вещи остались на месте смерти: ${Math.floor(g[1])} ${Math.floor(g[2])} ${Math.floor(g[3])}. Они не пропадут; место отмечено на карте и столбом света.`, { system: true });
        else if (m.list.length < before) this.#flashName('Вещи собраны');
        break;
      }
      case 'needs':
        this.#onNeeds(m);
        break;
      case 'harm':
        this.#harm(m);
        break;
      case 'boil':
        this.#onBoil(m);
        break;
      case 'fx':
        this.remote.setPoison(m.id, m.poison);
        break;
      case 'equip': {
        const other = this.remote.list.get(m.id);
        if (other) other.item = m.item;
        break;
      }
      case 'worn':
        this.remote.setWorn(m.id, m.list);
        break;
      case 'gesture':
        this.remote.list.get(m.id)?.gesture.start(m.item, m.place);
        break;
      case 'act':
        this.remote.setAct(m.id, m.a);
        break;
      case 'mode':
        this.mode = m.mode;
        this.invUI.setCreative(m.mode === 'creative');
        this.#stopDig();
        break;
      case 'items':
        this.dropped.upsert(m.list);
        break;
      case 'difficulty': this.enemies.setting.value=m.value;break;
      case 'enemies': this.enemies.receive(m);break;
      case 'enemyHurt': {
        this.enemyRev = m.rev;
        if (this.respawning) break;
        this.#knockback(m);
        this.sounds?.play('hurt');
        this.hurtT = 0;
        this.#hurtFlash(false, false);
        this.hp = m.hp;
        this.hpSync = new HpSync(this.hp);
        if (m.hp) this.#renderHearts();
        else this.#respawn('Вас победил ' + species[m.kind].name, null, true);
        break;
      }
      case 'hurt': {
        if (this.respawning) break;
        this.#knockback(m);
        this.#damage(m.amount, `Вас победил ${m.nick}`, m.by);
        break;
      }
      case 'sheep':
        this.sheepView.upsert(m.list);
        break;
      case 'music':
        this.#playMusic(m.name);
        break;
      case 'sheepGone':
        this.sheepView.remove(m.id, m.dead ? m.t : null);
        break;
      case 'sheepHit':
        this.sheepView.flash(m.id);
        break;
      case 'hit': {
        this.remote.flash(m.id);
        const r = this.remote.list.get(m.id);
        if (r && this.sounds) {
          const gain = distanceGain(r.pos.distanceTo(this.camera.position));
          if (gain) this.sounds.play('hurt', gain);
        }
        break;
      }
      case 'itemGone': {
        let to = null;
        if (m.to === this.myId) {
          to = this.player.pos.clone();
          to.y += 0.9;
          this.sounds?.play('pickup');
        } else if (m.to !== null) {
          const r = this.remote.list.get(m.to);
          if (r) to = r.pos.clone().setY(r.pos.y + 0.9);
        }
        this.dropped.remove(m.eid, to);
        break;
      }
    }
  }

  // После переподключения: мир и игроки — как на сервере
  #resync(w) {
    if(this.invUI.chest)this.invUI.close();
    this.season.fires.clear();this.home.sleep({list:[],total:0});this.home.lids.clear();this.closedToken=0;
    this.myId = w.id;
    this.host = w.host;
    this.time = w.time;
    this.day = w.day;
    this.skyState = w.sky;
    this.falling.finishAll();
    // Убрать свои изменения, которые сервер так и не подтвердил, и заново запросить изменения всех чанков:
    // ответы полностью заменят то, что было (пока нас не было, мир мог измениться)
    this.pending.revert(this.world);
    this.world.refetchAll();
    this.blockEvent = true;
    this.remote.clear();
    for (const p of w.players) this.remote.add(p);
    this.#sendSkin(w);
    this.player.pos.set(w.pos.x, w.pos.y, w.pos.z);
    this.player.vel.set(0, 0, 0);
    this.player.flyAllowed = w.fly === true;
    this.respawning = null; // позиция — из welcome
    this.graves.set([]); // места смерти сервер пришлёт заново
    this.mode = w.mode ?? this.mode;
    this.invUI.setCreative(this.mode === 'creative');
    this.invSeq = 0;
    this.invPending = [];
    this.inv = unpackInventory(w.inv);
    this.sheepView.list.clear(); // овцы придут заново с чанками
    this.#renderInventory();
    // Выживание: жажда — как на сервере; здоровье восстанавливается по последнему состоянию сервера.
    // Начатое питьё и кипячение сервер забыл; костры сверятся с чанками, которые придут заново
    this.needs = { th: w.needs.th, ps: w.needs.ps, on: w.thirst };
    this.airState = createAir();
    this.airBubbleT = 0;
    this.#renderAir();
    this.poisoned = w.needs.ps > 0;
    this.#renderNeeds();
    this.enemies.list.clear();this.enemyRev=0;this.enemies.setting.value=w.difficulty;
    if(this.sheepDebug.open)this.net.send({type:'enemyDebug',open:true});
    this.hp = w.hp;
    this.hpSync = new HpSync(w.hp);
    this.#renderHearts();
    this.useCtl.reset();
    this.boil = null;
    this.dom.boil.hidden = true;
    this.chat.add(null, 'Связь восстановлена.', { system: true });
  }

  #onNetStatus(s) {
    this.ui.onNet?.(s);
    if (this.local && s.state === 'lost') {
      this.exit(s.message, { restart: true });
      return;
    }
    const el = this.dom.netstatus;
    if (s.state === 'reconnecting') {
      const why = s.reason === 'timeout' ? 'Нет ответа от сервера' : 'Связь с сервером потеряна';
      el.textContent = `${why}. Переподключение… (попытка ${s.attempt} из ${s.max})`;
      el.hidden = false;
    } else if (s.state === 'online') {
      el.hidden = true;
    } else if (s.state === 'lost') {
      // Связь не вернулась — предложить попробовать ещё раз; после отказа сервера (кик, версия) — нет
      this.exit(s.message, { retry: !s.fatal });
    }
  }

  #network(dt) {
    const hp=this.hpSync.tick(dt);if(hp!==null)this.net.send({type:'hp',v:hp,rev:this.enemyRev});
    this.timers.send += dt;
    if (this.timers.send < SEND_EVERY) return;
    this.timers.send = 0;
    this.#sendMove(false);
  }

  #sendMove(force) {
    const p = this.player;
    const r = (v) => Math.round(v * 100) / 100;
    const sn = p.crouch && !p.fly ? 1 : p.climb ? climbPose(p.climb, p.pos.y) : 0; // 1 — присел: хитбокс 1.5, поза у других, овцы не пугаются; от 2 — лезет
    const msg = { type: 'move', slot:this.selected,x: p.pos.x, y: p.pos.y, z: p.pos.z, yaw: r(p.yaw), pitch: r(p.pitch), sn };
    const key = `${msg.x},${msg.y},${msg.z},${msg.yaw},${msg.pitch},${sn},${this.selected}`;
    if (!force && key === this.lastSent) return;
    this.lastSent = key;
    this.net.send(msg);
  }
}
