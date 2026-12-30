// Плавное движение, анимации овцы (позы каждые 50 мс), модель и лица → golden/mobs.bin.gz, golden/mobs.json.gz.
import { mulberry32, Numbers, saveJson, use } from './lib.mjs';
const M = await use('motion.js'), A = await use('mob-anim.js'), C = await use('sheep-clips.js'), G = await use('sheep-rig.js'), F = await use('sheep-faces.js');
const out = new Numbers(), info = {};
// Движение: снимки приходят неровно, существо идёт, стоит, переносится; кадры — чаще снимков
{
  const r = mulberry32(41);
  for (let run = 0; run < 6; run++) {
    const play = new M.Playback(), track = new M.Track(), p = { x: 0, y: 10, z: 0 }, seen = { x: 0, y: 0, z: 0 };
    let server = 100, vx = 3, vz = 0, wait = 0;
    const every = run % 3 === 2 ? 0.4 : 0.05;
    let moved = 0;
    for (let k = 0; k < 1500; k++) {
      const dt = 0.006 + r() * 0.02;
      server += dt;
      wait -= dt;
      let got = 0;
      if (wait <= 0) {
        wait = 0.05 + r() * 0.02;
        moved += wait;
        if (moved >= every) { p.x += vx * moved; p.z += vz * moved; moved = 0; if (r() < 0.05) { vx = (r() - 0.5) * 8; vz = r() < 0.3 ? 0 : (r() - 0.5) * 8; if (r() < 0.3) vx = vz = 0; } if (r() < 0.05) p.y += r() < 0.5 ? 1 : -1; }
        if (r() < 0.004) p.x += 40;
        if (r() < 0.002) server -= 50;
        got = 1;
        play.receive(server - r() * 0.02);
        track.push(server, p.x, p.y, p.z, play.at);
      }
      play.step(dt);
      if (play.at !== null) track.read(play.at, dt, seen);
      out.push(dt, got, play.last ?? 0, server, p.x, p.y, p.z, play.at ?? -1, play.delay, seen.x, seen.y, seen.z);
    }
  }
}
// Клипы: каждый целиком и с повтором, через 50 мс; потом случайные переходы с пружинами и событиями
{
  const names = G.PARTS.map((p) => p.name), clips = A.compileClips(C.SHEEP_CLIPS, names);
  const make = () => new A.Animator({ parts: names, clips, layers: C.SHEEP_LAYERS, springs: C.SHEEP_SPRINGS });
  const an = make(), pose = G.createPose();
  const put = () => { for (const q of pose.list) out.push(...q.pos, ...q.rot, ...q.scl); out.push(an.look, an.upperWeight); };
  info.clips = clips.list.map((c) => [c.name, c.duration, c.loop, c.speedRef]);
  info.events = [];
  for (const c of clips.list) {
    const st = an.createState(c.index);
    an.play(st, c.name, 0, 1, 0, 0);
    for (let t = 0; t <= c.duration * 1.6 + 0.01; t += 0.05) { const ev = []; an.evaluate(st, t, pose, ev); put(); info.events.push(ev.map((e) => e.index)); }
  }
  const r = mulberry32(42), st = an.createState(17), acc = new Float32Array(an.sources.length * 4);
  let clock = 5000;
  info.plays = [];
  for (let k = 0; k < 4000; k++) {
    const dt = 0.05;
    clock += dt;
    if (r() < 0.05) { const i = Math.floor(r() * clips.list.length), start = Math.round((clock - r() * 0.2) * 100) / 100, rate = r() < 0.7 ? 1 : 0.5 + r(); an.play(st, i, start, rate, clock, start + 0.05); info.plays.push([k, i, start, rate]); }
    const ev = [];
    an.evaluate(st, clock, pose, ev);
    info.events.push(ev.map((e) => e.index));
    for (let i = 0; i < acc.length; i++) acc[i] = (r() - 0.5) * 40;
    an.springStep(st, dt, acc);
    an.springApply(st, pose);
    out.push(...acc);
    put();
    if (k % 50 === 0) for (const p of Object.values(G.solvePose(pose))) out.push(...p.R, ...p.t, ...p.scl);
  }
  const b = G.poseBounds(pose);
  out.push(...b.lo, ...b.hi);
}
info.hitbox = G.HITBOX;
info.tint = Array.from({ length: 60 }, (_, i) => G.woolTint(i * 37 - 100));
info.local = Array.from({ length: 20 }, (_, i) => G.toSheepLocal(i, 2, -i, 1, 1, 1, i * 0.7));
info.ease = A.EASES.map((e) => Array.from({ length: 21 }, (_, i) => A.ease(e, i / 20)));
info.hash = Array.from({ length: 100 }, (_, i) => A.hash01(i, i * 7919, -i, i % 5));
info.faceNames = F.FACE_NAMES;
info.faces = F.FACE_NAMES.map((n) => F.faceGrid(n));
info.colors = Object.fromEntries(Object.entries(F.FACE_COLORS));
info.boxes = G.PARTS.filter((p) => p.box).map((p) => Object.values(G.boxFaces(p.box)));
info.parts = G.PARTS.map((p) => [p.name, p.parent, p.pivot, p.rot0 ?? [0, 0, 0], p.box?.from ?? null, p.box?.size ?? p.plane?.size ?? null, p.box?.uv ?? null, p.paint ?? null]);
info.palette = G.PALETTE;
{
  const r = mulberry32(43), st = { shownBy: 0, override: null, overrideT: 0, evFace: 0, evFaceT: 0, sleep: 0, blinkLeft: 0 };
  info.show = Array.from({ length: 3000 }, () => {
    const p = r(), dt = 0.02 + r() * 0.05;
    let set = null;
    if (p < 0.004) set = ['sent', st.shownBy = Math.floor(r() * 9)];
    else if (p < 0.03) set = ['sent', st.shownBy = 0];
    else if (p < 0.034) { st.override = Math.floor(r() * 9); st.overrideT = r() * 2; set = ['forced', st.override, st.overrideT]; }
    else if (p < 0.04) { st.evFace = Math.floor(r() * 9); st.evFaceT = r() * 2; set = ['event', st.evFace, st.evFaceT]; }
    else if (p < 0.042) set = ['sleep', st.sleep = st.sleep ? 0 : 1];
    return [set, dt, F.faceToShow(st, dt, r)];
  });
}
saveJson('mobs.json.gz', info);
out.save('mobs.bin.gz');
