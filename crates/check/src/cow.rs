//! Корова игры против Cow.blend: файл, сетка, картинки, скелет, каждый кадр каждого клипа и середины между кадрами.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::Path;

use dreamland_core::mobs::cow::{COW, CowAnimation, Expression, Interpolation, JOINTS, Matrices, Model, Pose, Tracks, skinned};
use glam::{Affine3A, DMat3, DVec3, Quat, Vec3, Vec3A};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Допуски из задания. Ослаблять их, чтобы проверка прошла, нельзя
pub const PLACE: f64 = 0.001;
pub const DEGREES: f64 = 0.1;
pub const SIZE: f64 = 0.001;
/// Сколько первых расхождений показывать целиком
const SHOWN: usize = 12;

static GLB: &[u8] = include_bytes!("../../core/data/Cow.glb");
static MANIFEST: &[u8] = include_bytes!("../../../golden/cow/manifest.json");
static POSES: &[u8] = include_bytes!("../../../golden/cow/poses.bin.gz");

/// Самое большое отклонение и где оно
#[derive(Clone, Default, Debug)]
pub struct Most {
    pub value: f64,
    pub place: String,
}

impl Most {
    fn see(&mut self, value: f64, place: impl FnOnce() -> String) {
        // Не число — хуже любого числа
        if value > self.value || value.is_nan() {
            *self = Self { value: if value.is_nan() { f64::INFINITY } else { value }, place: place() };
        }
    }
}

#[derive(Default)]
pub struct Report {
    /// Что проверено: по строке
    pub done: Vec<String>,
    /// Что не проверено и почему
    pub skipped: Vec<String>,
    pub fails: Vec<String>,
    /// Клип → наибольшие отклонения: место костей, поворот, размер, вершины
    pub clips: Vec<(String, usize, [Most; 4])>,
    /// Худшее по всем кадрам: место, поворот, размер кости, вершина, копыто
    pub worst: BTreeMap<&'static str, Most>,
    pub frames: usize,
    pub halves: usize,
}

impl Report {
    fn check(&mut self, ok: bool, what: impl Into<String>, wrong: impl FnOnce() -> String) {
        if ok { self.done.push(what.into()) } else { self.fails.push(format!("[FAIL] {}\n{}", what.into(), wrong())) }
    }

    fn worst(&mut self, key: &'static str, value: f64, place: impl FnOnce() -> String) {
        self.worst.entry(key).or_default().see(value, place);
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for d in &self.done {
            let _ = writeln!(out, "[ OK ] {d}");
        }
        if !self.clips.is_empty() {
            let _ = writeln!(
                out,
                "\n{:<16} {:>6} {:>10} {:>10} {:>10} {:>10}",
                "Клип", "кадров", "кость", "поворот°", "размер", "вершина"
            );
            for (name, frames, [a, b, c, d]) in &self.clips {
                let _ = writeln!(
                    out,
                    "{name:<16} {frames:>6} {:>10.6} {:>10.5} {:>10.6} {:>10.6}",
                    a.value, b.value, c.value, d.value
                );
            }
            let _ = writeln!(out, "\nНаибольшие отклонения (допуск: место {PLACE}, поворот {DEGREES}°, размер {SIZE})");
            for (key, m) in &self.worst {
                let _ = writeln!(out, "  {key:<28} {:.6}  {}", m.value, m.place);
            }
        }
        for s in &self.skipped {
            let _ = writeln!(out, "[SKIP] {s}");
        }
        for f in self.fails.iter().take(SHOWN) {
            let _ = writeln!(out, "\n{f}");
        }
        if self.fails.len() > SHOWN {
            let _ = writeln!(out, "\n…и ещё {} расхождений", self.fails.len() - SHOWN);
        }
        out
    }
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn sha_floats(v: impl Iterator<Item = f32>) -> String {
    hex(&v.flat_map(f32::to_le_bytes).collect::<Vec<u8>>())
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().map_or(Vec::new(), |a| a.iter().filter_map(Value::as_f64).collect())
}

fn all(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn word(v: &Value) -> &str {
    v.as_str().unwrap_or("?")
}

/// Из осей Blender (Z вверх) в оси glTF (Y вверх) — только для сравнения: в игре такого перевода нет
fn turned(p: DVec3) -> DVec3 {
    DVec3::new(p.x, p.z, -p.y)
}

/// Числа поз: разности кадр за кадром
struct Tape<'a> {
    data: &'a [u8],
    at: usize,
    was: BTreeMap<&'static str, Vec<i32>>,
}

impl Tape<'_> {
    fn next(&mut self, key: &'static str, count: usize, unit: f64) -> Vec<f64> {
        let was = self.was.entry(key).or_insert_with(|| vec![0; count]);
        for w in was.iter_mut() {
            let b = &self.data[self.at..self.at + 4];
            *w += i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            self.at += 4;
        }
        was.iter().map(|&v| f64::from(v) * unit).collect()
    }
}

/// Угол между направлениями, градусы: через векторное произведение — точно и у малых углов
fn angle(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b)).to_degrees()
}

/// Угол между поворотами, градусы: q и −q — один и тот же поворот
fn apart(a: Quat, b: [f64; 4]) -> f64 {
    let (a, b) = (a.as_dquat(), glam::DQuat::from_array(b).normalize());
    let d = a.normalize().conjugate() * b;
    (2.0 * d.xyz().length().atan2(d.w.abs())).to_degrees()
}

/// Что сравнивать: модель, которой рисует игра, или чужая — чтобы проверить саму проверку
pub fn validate(source: Option<&Path>) -> Report {
    validate_model(&COW, source)
}

pub fn validate_model(cow: &Model, source: Option<&Path>) -> Report {
    let mut r = Report::default();
    let m: Value = match serde_json::from_slice(MANIFEST) {
        Ok(m) => m,
        Err(e) => {
            r.fails.push(format!("[FAIL] Эталон не читается: {e}"));
            return r;
        }
    };
    originals(&mut r, &m, source);
    let bytes = hex(GLB);
    let wanted = word(&m["files"]["Cow.glb"]);
    r.check(bytes == wanted, "В игре тот же Cow.glb, с которого снят эталон", || {
        format!("в игре {bytes}\nв эталоне {wanted}")
    });
    counts(&mut r, &m, cow);
    skeleton(&mut r, &m, cow);
    let map = geometry(&mut r, &m, cow);
    pictures(&mut r, &m, cow);
    clips(&mut r, &m, cow);
    frames(&mut r, &m, cow, &map);
    r
}

/// Исходники автора: ни один файл не изменился с тех пор, как снят эталон
fn originals(r: &mut Report, m: &Value, source: Option<&Path>) {
    let Some(source) = source else {
        r.skipped.push("Исходники автора не сверены: папка art/Cow не указана (cow_validate <папка>)".into());
        return;
    };
    let files = m["files"].as_object().into_iter().flatten();
    let mut count = 0;
    for (name, sha) in files {
        count += 1;
        match std::fs::read(source.join(name)) {
            Ok(raw) if hex(&raw) == word(sha) => {}
            Ok(raw) => r.fails.push(format!("[FAIL] Исходный файл изменился: {name}\nбыло  {}\nстало {}", word(sha), hex(&raw))),
            Err(e) => r.fails.push(format!("[FAIL] Исходный файл не читается: {name}: {e}")),
        }
    }
    if r.fails.is_empty() {
        r.done.push(format!("Исходники автора не изменились: файлов {count}"));
    }
}

fn counts(r: &mut Report, m: &Value, cow: &Model) {
    let triangles: usize = cow.parts.iter().map(|p| p.index.len() / 3).sum();
    let mut meshes: Vec<&str> = cow.parts.iter().map(|p| p.mesh.as_str()).collect();
    meshes.dedup();
    let frames: usize = cow.clips.iter().map(|c| c.times.len()).sum();
    let have = [triangles, meshes.len(), cow.joints.len(), cow.clips.len(), frames, Expression::ALL.len(), cow.materials.len()];
    let count = |key: &str| m[key].as_u64().unwrap_or(0) as usize;
    let listed: usize = all(&m["clips"]).iter().map(|c| c["frames"].as_u64().unwrap_or(0) as usize).sum();
    let faces = all(&m["bones"]).iter().filter(|b| word(&b["name"]).starts_with("Face.")).count();
    let blender = [
        count("triangles"),
        count("meshes"),
        all(&m["bones"]).len(),
        all(&m["clips"]).len(),
        listed,
        faces,
        all(&m["materials"]).len(),
    ];
    // Числа из задания: эталон тоже обязан им отвечать
    let task = [900, 4, 47, 20, 1138, 12, 2];
    r.check(
        have == blender && have == task && count("blenderBones") == 51 && count("fps") == 30,
        "Треугольников 900, сеток 4, костей 47 (в Blender 51), клипов 20, кадров 1138, выражений 12, картинок 2, 30 к/с",
        || format!("в игре  {have:?}\nв Blender {blender:?}\nв задании {task:?}"),
    );
}

fn skeleton(r: &mut Report, m: &Value, cow: &Model) {
    let bones = all(&m["bones"]);
    let mut wrong = Vec::new();
    let (mut place, mut turn) = (Most::default(), Most::default());
    for (i, (j, b)) in cow.joints.iter().zip(bones).enumerate() {
        let parent = j.parent.map(|p| cow.joints[p].name.as_str());
        if j.name != word(&b["name"]) || parent != b["parent"].as_str() || parent != b["blenderParent"].as_str() {
            wrong.push(format!("кость {i}: {} на {parent:?}, в Blender {} на {}", j.name, b["name"], b["blenderParent"]));
        }
        let bind = numbers(&b["inverseBind"]);
        let have = glam::Mat4::from(j.inverse_bind).to_cols_array();
        let off = have.iter().zip(&bind).map(|(&a, &b)| (f64::from(a) - b).abs()).fold(0.0, f64::max);
        if off > 1e-6 || bind.len() != 16 {
            wrong.push(format!("{}: обратная матрица исходной позы, отличие {off}", j.name));
        }
        // Исходная поза в glTF — это обратные матрицы; места самих узлов — поза, в которой был Blender при выгрузке
        let (p, t, _) = against(&j.inverse_bind.inverse(), &numbers(&b["rest"]));
        place.see(p, || j.name.clone());
        turn.see(t, || j.name.clone());
        // …и на экран они не попадают: каждый клип ведёт каждую кость целиком
        let whole = |t: &Tracks| t.at.is_some() && t.turn.is_some() && t.size.is_some();
        if !cow.clips.iter().all(|c| whole(&c.tracks[i])) {
            wrong.push(format!("{}: есть клип, где у кости не все дорожки", j.name));
        }
    }
    r.check(wrong.is_empty(), "Кости: имена, порядок, родители, обратные матрицы", || wrong.join("\n"));
    let what = format!("Исходная поза костей как в Blender: место ±{:.6}, поворот ±{:.5}°", place.value, turn.value);
    r.check(place.value <= PLACE && turn.value <= DEGREES, what, || format!("{} и {}", place.place, turn.place));
}

/// Матрица игры против матрицы 3×4 из Blender: место, поворот осей в градусах, размер
fn against(have: &Affine3A, want: &[f64]) -> (f64, f64, f64) {
    if want.len() != 12 {
        return (f64::NAN, f64::NAN, f64::NAN);
    }
    let column = |k: usize| turned(DVec3::new(want[k], want[4 + k], want[8 + k]));
    let mine = |v: Vec3A| Vec3::from(v).as_dvec3();
    let axes = [have.matrix3.x_axis, have.matrix3.y_axis, have.matrix3.z_axis].map(mine);
    let (mut turn, mut size) = (0.0_f64, 0.0_f64);
    for (k, a) in axes.into_iter().enumerate() {
        turn = turn.max(angle(a, column(k)));
        size = size.max((a.length() - column(k).length()).abs());
    }
    (mine(have.translation).distance(column(3)), turn, size)
}

/// Каждый треугольник игры лежит на своей грани Blender: места, развёртка, нормаль, кость, материал. Отдаёт номер вершины
/// Blender для каждой вершины игры — по нему потом сверяются кадры
fn geometry(r: &mut Report, m: &Value, cow: &Model) -> Vec<Vec<usize>> {
    let rest: Vec<DVec3> = all(&m["rest"]).iter().map(|p| turned(DVec3::from_slice(&numbers(p)))).collect();
    struct Face {
        points: Vec<usize>,
        uv: Vec<[f64; 2]>,
        normal: DVec3,
        bone: String,
        used: Vec<[usize; 3]>,
    }
    let mut faces: BTreeMap<(String, String), Vec<Face>> = BTreeMap::new();
    for p in all(&m["polygons"]) {
        let uv = all(&p["uv"]).iter().map(numbers).map(|v| [v[0], 1.0 - v[1]]).collect();
        faces.entry((word(&p["mesh"]).into(), word(&p["material"]).into())).or_default().push(Face {
            points: numbers(&p["points"]).iter().map(|&v| v as usize).collect(),
            uv,
            normal: turned(DVec3::from_slice(&numbers(&p["normal"]))),
            bone: word(&p["bone"]).into(),
            used: Vec::new(),
        });
    }
    let (mut wrong, mut map) = (Vec::new(), Vec::new());
    for (part, listed) in cow.parts.iter().zip(all(&m["primitives"])) {
        let material = &cow.materials[part.material].name;
        let floats = [
            ("positions", sha_floats(part.vertices.iter().flat_map(|v| v.at))),
            ("normals", sha_floats(part.vertices.iter().flat_map(|v| v.normal))),
            ("uv", sha_floats(part.vertices.iter().flat_map(|v| v.uv))),
            ("weights", sha_floats(part.vertices.iter().flat_map(|v| v.weights))),
            ("indices", hex(&part.index.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>())),
        ];
        for (key, sha) in floats {
            if sha != word(&listed[key]) {
                wrong.push(format!("{} / {material}: {key} — числа не те, что в файле", part.mesh));
            }
        }
        if part.vertices.iter().any(|v| v.weights != [1.0, 0.0, 0.0, 0.0]) || listed["rigid"] != true {
            wrong.push(format!("{} / {material}: вершина не на одной кости", part.mesh));
        }
        let mut of = vec![usize::MAX; part.vertices.len()];
        let own = faces.entry((part.mesh.clone(), material.clone())).or_default();
        for (t, tri) in part.index.as_chunks::<3>().0.iter().enumerate() {
            let corners = tri.map(|i| &part.vertices[usize::from(i)]);
            let fits = |f: &Face| -> Option<[usize; 3]> {
                let mut found = [0; 3];
                for (to, v) in found.iter_mut().zip(corners) {
                    let at = Vec3::from(v.at).as_dvec3();
                    *to = (0..f.points.len()).find(|&k| {
                        let uv = f.uv[k];
                        rest[f.points[k]].distance(at) < 1e-5
                            && (uv[0] - f64::from(v.uv[0])).abs() < 1e-5
                            && (uv[1] - f64::from(v.uv[1])).abs() < 1e-5
                            && Vec3::from(v.normal).as_dvec3().distance(f.normal) < 1e-3
                            && cow.joints[usize::from(v.joints[0])].name == f.bone
                    })?;
                }
                // Обход вершин — в ту же сторону: иначе модель зеркальна
                let [a, b, c] = corners.map(|v| Vec3::from(v.at).as_dvec3());
                ((b - a).cross(c - a).dot(f.normal) > 0.0).then_some(found)
            };
            // Одинаковых граней (спрятанные маски) может быть несколько: берём ту, где ещё есть место
            let free = |f: &Face, c: &[usize; 3]| f.used.len() + 2 < f.points.len() && !f.used.contains(c);
            let hit = own.iter_mut().find_map(|f| fits(f).filter(|c| free(f, c)).map(|c| (c, f)));
            match hit {
                Some((c, f)) => {
                    f.used.push(c);
                    for (i, k) in tri.iter().zip(c) {
                        of[usize::from(*i)] = f.points[k];
                    }
                }
                None => wrong.push(format!("{} / {material}: треугольнику {t} нет пары в Blender", part.mesh)),
            }
        }
        map.push(of);
    }
    let lost = faces.values().flatten().filter(|f| f.used.len() + 2 != f.points.len()).count();
    if lost > 0 {
        wrong.push(format!("граней Blender, закрытых не полностью: {lost}"));
    }
    r.check(
        wrong.is_empty(),
        "Сетка: каждая грань Blender на месте — точки, развёртка, нормали, кости, обход, материал",
        || wrong.join("\n"),
    );
    map
}

fn pictures(r: &mut Report, m: &Value, cow: &Model) {
    let mut wrong = Vec::new();
    for (have, want) in cow.materials.iter().zip(all(&m["materials"])) {
        let pixels = decode(have.png);
        if have.name != word(&want["name"])
            || hex(have.png) != word(&want["image"])
            || pixels.as_ref().map(|p| (p.0, p.1, hex(&p.2))) != Ok((256, 256, word(&want["pixels"]).to_owned()))
            || have.double_sided != (want["doubleSided"] == true)
            || want["alpha"] != "OPAQUE"
        {
            wrong.push(format!("{}: картинка или свойства материала", have.name));
        }
        // 9728 — ближайшая точка, без сглаживания
        if numbers(&want["filter"]) != [9728.0, 9728.0] {
            wrong.push(format!("{}: в исходнике другое сглаживание", have.name));
        }
        if want["image"] != m["files"][format!("{}.png", have.name)] {
            wrong.push(format!("{}: картинка в модели не та, что рядом с ней", have.name));
        }
    }
    r.check(
        wrong.is_empty(),
        "Картинки: 256×256, точка в точку как в Blender и в PNG автора, без сглаживания",
        || wrong.join("\n"),
    );
}

fn decode(png: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut d = png::Decoder::new(std::io::Cursor::new(png));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = d.read_info().map_err(|e| e.to_string())?;
    let mut out = vec![0; reader.output_buffer_size().ok_or("картинка слишком велика")?];
    let info = reader.next_frame(&mut out).map_err(|e| e.to_string())?;
    if info.color_type != png::ColorType::Rgba {
        return Err(format!("цвет {:?}", info.color_type));
    }
    Ok((info.width, info.height, out))
}

fn clips(r: &mut Report, m: &Value, cow: &Model) {
    let mut wrong = Vec::new();
    for (i, a) in CowAnimation::ALL.into_iter().enumerate() {
        let name = a.name();
        if a as usize != i || CowAnimation::find(name) != Some(a) {
            wrong.push(format!("{name}: номер и имя разошлись"));
        }
        let Some(want) = all(&m["clips"]).iter().find(|c| word(&c["name"]) == name) else {
            wrong.push(format!("{name}: в Blender такого клипа нет"));
            continue;
        };
        let have = &cow.clips[i];
        if have.times.len() as u64 != want["frames"].as_u64().unwrap_or(0) {
            wrong.push(format!("{name}: кадров {}, в Blender {}", have.times.len(), want["frames"]));
        }
        if sha_floats(have.times.iter().copied()) != word(&want["times"]) {
            wrong.push(format!("{name}: время ключей не то, что в файле"));
        }
        if f64::from(have.duration) != want["duration"].as_f64().unwrap_or(-1.0) {
            wrong.push(format!("{name}: длина {}, в файле {}", have.duration, want["duration"]));
        }
        if a.looped() != (want["loop"] == true) {
            wrong.push(format!("{name}: повтор {}, в Blender {}", a.looped(), want["loop"]));
        }
        // Дорожки: сколько их и какие переключаются без перехода
        let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
        let mut step = Vec::new();
        for (j, Tracks { at, turn, size }) in cow.joints.iter().zip(&have.tracks) {
            let of = |i: Interpolation| if i == Interpolation::Step { "STEP" } else { "LINEAR" };
            let (at, turn, size) = (at.as_ref().map(|t| t.how), turn.as_ref().map(|t| t.how), size.as_ref().map(|t| t.how));
            for (path, how) in [("translation", at), ("rotation", turn), ("scale", size)] {
                if let Some(how) = how {
                    *kinds.entry(format!("{path} {}", of(how))).or_default() += 1;
                }
            }
            if [at, turn, size].contains(&Some(Interpolation::Step)) {
                step.push(j.name.as_str());
            }
        }
        step.sort_unstable();
        let listed: BTreeMap<String, u64> =
            want["channels"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0))).collect();
        let words = |v: &Value| -> Vec<String> { all(v).iter().map(|s| word(s).to_owned()).collect() };
        // `held` снят из самого Blender, `step` — из GLB: должны совпасть все трое
        if kinds != listed || words(&want["step"]) != step || words(&want["held"]) != step {
            wrong.push(format!("{name}: дорожки {kinds:?}, в файле {listed:?}; без перехода {step:?}"));
        }
    }
    r.check(wrong.is_empty(), "Клипы: 20 имён, время ключей, длины, повторы, дорожки LINEAR и STEP", || wrong.join("\n"));
}

/// Лицо и зрачки по списку «с какого кадра»
fn look(runs: &Value, frame: usize) -> &str {
    let from = |r: &&Value| r[0].as_u64().unwrap_or(0) as usize <= frame;
    all(runs).iter().take_while(from).last().map_or("?", |r| word(&r[1]))
}

struct Case<'a> {
    clip: &'a str,
    frame: String,
}

fn mismatch(c: &Case, bone: &str, what: &str, want: &str, have: &str, off: &str) -> String {
    format!(
        "[FAIL] Cow animation mismatch\nClip: {}\nFrame: {}\nBone: {bone}\nExpected {what}: {want}\nActual {what}: {have}\nDeviation: {off}",
        c.clip, c.frame
    )
}

/// Кости относительно родителей: место, поворот, размер
fn locals(r: &mut Report, cow: &Model, c: &Case, pose: &Pose, want: &[f64], most: &mut [Most; 4]) {
    for ((joint, have), want) in cow.joints.iter().zip(pose).zip(want.as_chunks::<10>().0) {
        // У корня родителя нет: в файле он уже повёрнут в оси glTF, в Blender — ещё нет
        let (mut at, mut turn) =
            (DVec3::new(want[0], want[1], want[2]), glam::DQuat::from_xyzw(want[3], want[4], want[5], want[6]));
        if joint.parent.is_none() {
            let up = DMat3::from_cols(turned(DVec3::X), turned(DVec3::Y), turned(DVec3::Z));
            (at, turn) = (turned(at), glam::DQuat::from_mat3(&up) * turn);
        }
        let size = DVec3::new(want[7], want[8], want[9]);
        let off = [
            have.at.as_dvec3().distance(at),
            apart(have.turn, turn.to_array()),
            (have.size.as_dvec3() - size).abs().max_element(),
        ];
        let place = || format!("{} / кадр {} / {}", c.clip, c.frame, joint.name);
        for (k, (key, limit)) in
            [("кость: место", PLACE), ("кость: поворот°", DEGREES), ("кость: размер", SIZE)].iter().enumerate()
        {
            r.worst(key, off[k], place);
            most[k].see(off[k], place);
            if off[k] > *limit || off[k].is_nan() {
                let (what, want, have) = match k {
                    0 => ("position", format!("{at:.5}"), format!("{:.5}", have.at)),
                    1 => ("rotation", format!("{turn:.5}"), format!("{:.5}", have.turn)),
                    _ => ("scale", format!("{size:.5}"), format!("{:.5}", have.size)),
                };
                r.fails.push(mismatch(c, &joint.name, what, &want, &have, &format!("{:.6}", off[k])));
            }
        }
    }
}

fn frames(r: &mut Report, m: &Value, cow: &Model, map: &[Vec<usize>]) {
    let mut data = Vec::new();
    if let Err(e) = flate2::read::GzDecoder::new(POSES).read_to_end(&mut data) {
        r.fails.push(format!("[FAIL] Позы эталона не читаются: {e}"));
        return;
    }
    let same = hex(&data) == word(&m["poses"]);
    r.check(same, "Позы эталона — те, что записал Blender", || {
        "golden/cow/poses.bin.gz не от этого манифеста".into()
    });
    let points = all(&m["rest"]).len();
    let list = all(&m["clips"]);
    let count = |c: &Value| c["frames"].as_u64().unwrap_or(0) as usize;
    let (total, halves) = (list.iter().map(count).sum::<usize>(), list.iter().map(|c| count(c).saturating_sub(1)).sum::<usize>());
    if !same || data.len() != 4 * (total * (JOINTS * 22 + points * 3) + halves * JOINTS * 10) {
        r.fails.push("[FAIL] В эталоне не столько кадров, сколько в манифесте".into());
        return;
    }
    let (bones, unit) = (m["units"]["bones"].as_f64().unwrap_or(f64::NAN), m["units"]["points"].as_f64().unwrap_or(f64::NAN));
    let mut tape = Tape { data: &data, at: 0, was: BTreeMap::new() };
    let before = r.fails.len();
    let (mut pose, mut whole, mut skin): (Pose, Matrices, Matrices) =
        (cow.rest(), [Affine3A::IDENTITY; JOINTS], [Affine3A::IDENTITY; JOINTS]);
    for c in list {
        let name = word(&c["name"]);
        let mut most: [Most; 4] = Default::default();
        let Some(anim) = CowAnimation::find(name) else {
            r.fails.push(format!("[FAIL] Клипа {name} в игре нет"));
            return;
        };
        let clip = &cow.clips[anim as usize];
        for frame in 1..=count(c) {
            let case = Case { clip: name, frame: frame.to_string() };
            let want = tape.next("local", JOINTS * 10, bones);
            // Время кадра — по часам, а не по номеру ключа: так же его спрашивает игра
            cow.sample(clip, ((frame - 1) as f64 / 30.0) as f32, &mut pose);
            locals(r, cow, &case, &pose, &want, &mut most);
            let want = tape.next("whole", JOINTS * 12, bones);
            cow.solve(&pose, &mut whole);
            for (i, (joint, want)) in cow.joints.iter().zip(want.as_chunks::<12>().0).enumerate() {
                let off = against(&whole[i], want);
                let place = || format!("{name} / кадр {frame} / {}", joint.name);
                for (k, (key, off, limit)) in [
                    ("кость в модели: место", off.0, PLACE),
                    ("кость в модели: поворот°", off.1, DEGREES),
                    ("кость в модели: размер", off.2, SIZE),
                ]
                .into_iter()
                .enumerate()
                {
                    r.worst(key, off, place);
                    most[k].see(off, place);
                    if off > limit || off.is_nan() {
                        let what = ["global position", "global rotation", "global scale"][k];
                        let blender = turned(DVec3::new(want[3], want[7], want[11]));
                        let (a, b) = (format!("{blender:.5}"), format!("{:.5}", whole[i].translation));
                        r.fails.push(mismatch(&case, &joint.name, what, &a, &b, &format!("{off:.6}")));
                    }
                }
            }
            let want = tape.next("points", points * 3, unit);
            cow.skin(&whole, &mut skin);
            for (part, of) in cow.parts.iter().zip(map) {
                for (v, &p) in part.vertices.iter().zip(of) {
                    if p == usize::MAX {
                        continue; // уже отмечена как лишняя
                    }
                    let bone = &cow.joints[usize::from(v.joints[0])].name;
                    let (have, blender) = (skinned(v, &skin).0, turned(DVec3::from_slice(&want[p * 3..p * 3 + 3])));
                    let off = have.as_dvec3().distance(blender);
                    let place = || format!("{name} / кадр {frame} / {bone}, вершина {p}");
                    r.worst(if bone.starts_with("Hoof") { "копыта" } else { "вершины" }, off, place);
                    most[3].see(off, place);
                    if off > PLACE || off.is_nan() {
                        let (a, b) = (format!("{blender:.5}"), format!("{have:.5}"));
                        r.fails.push(mismatch(&case, bone, "vertex", &a, &b, &format!("{off:.6}")));
                    }
                }
            }
            face(r, cow, &case, &pose, look(&c["faces"], frame));
            r.frames += 1;
        }
        r.clips.push((name.to_owned(), count(c), most));
    }
    for c in list {
        let name = word(&c["name"]);
        let clip = CowAnimation::find(name).map_or(&cow.clips[0], |a| &cow.clips[a as usize]);
        let mut most: [Most; 4] = Default::default();
        for frame in 1..count(c) {
            let case = Case { clip: name, frame: format!("{frame}.5") };
            let want = tape.next("half", JOINTS * 10, bones);
            cow.sample(clip, ((frame as f64 - 0.5) / 30.0) as f32, &mut pose);
            locals(r, cow, &case, &pose, &want, &mut most);
            face(r, cow, &case, &pose, look(&c["faces"], frame));
            r.halves += 1;
        }
    }
    let ok = r.fails.len() == before;
    let (frames, halves) = (r.frames, r.halves);
    if ok {
        r.done.push(format!("Кадров сверено {frames} и середин между кадрами {halves}: кости, вершины, копыта, лица"));
    }
}

fn face(r: &mut Report, cow: &Model, c: &Case, pose: &Pose, want: &str) {
    let (name, pupils) = (want.trim_end_matches('+'), want.ends_with('+'));
    let have = cow.expression(pose).map(Expression::name);
    if have != Some(name) || cow.pupils(pose) != [pupils; 2] {
        let seen = format!("{} (зрачки {:?})", have.unwrap_or("ни одного или сразу несколько"), cow.pupils(pose));
        r.fails.push(mismatch(c, "Face.*", "expression", want, &seen, "другое лицо"));
    }
}
