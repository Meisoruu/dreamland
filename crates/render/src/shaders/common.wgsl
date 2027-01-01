// Общее для всех проходов: данные кадра, цвет неба, свет и туман. Цвета неба — в sRGB, остальное — в линейных.
// Перед pow, sqrt, normalize и делением отрицательное и ноль убраны: у разных карт там разный мусор.

struct Frame {
    view_proj: mat4x4<f32>,     // точки — от глаза
    right: vec3<f32>,           // правый край экрана: направление взгляда — ahead + x·right + y·up
    time: f32,
    up: vec3<f32>,
    sway_time: f32,
    ahead: vec3<f32>,
    under: f32,                 // камера под водой
    eye: vec3<f32>,             // x и z — внутри чанка камеры, y — настоящая высота
    fog_near: f32,
    zenith: vec3<f32>,
    fog_far: f32,
    horizon: vec3<f32>,
    haze: f32,
    glow: vec3<f32>,
    low_fog: f32,
    sun: vec3<f32>,
    low_y: f32,
    sun_color: vec3<f32>,
    sun_visible: f32,
    light: vec3<f32>,           // оттенок света по времени суток
    sky_level: f32,             // свет открытого неба: ночью 3, днём 14
    under_color: vec3<f32>,
    moon_visible: f32,
    block_color: vec3<f32>,     // свет костров, уже с мерцанием
    flicker: f32,
    chunk: vec2<i32>,           // чанк камеры
    wind: vec2<f32>,
    size: vec2<f32>,            // картинка мира, точек
    warm: f32,
    cool: f32,
    sun_matrix: mat4x4<f32>,    // точка от глаза → карта тени: x и y — от −1 до 1, глубина 1 — у солнца
    mirror_matrix: mat4x4<f32>, // точка от глаза → картинка отражения
    held: array<vec4<f32>, 4>,  // светящиеся предметы в руках: место от глаза и уровень света
    held_color: array<vec4<f32>, 4>,
    screen: vec2<f32>,          // экран, точек
    tan: vec2<f32>,             // половина поля зрения вширь и ввысь на расстоянии 1
    shade: f32,                 // сила тени; 0 — тени нет
    sun_texel: f32,             // точка карты тени, блоков
    mirror_y: f32,              // высота воды, которая отражает, — от глаза
    stars: f32,
    dots: f32,                  // точек картинки на точку интерфейса
    wisps: f32,                 // перистые полосы на небе
    ao: f32,                    // отсчётов затенения в щелях; 0 — без него
    finish: f32,                // итоговая обработка: 0 — низкая графика
    bloom: f32,
    flutter: f32,               // качаются ли листья и пламя: в карте тени — нет
    lava: f32,                  // камера в лаве
    swim: f32,                  // картинка плывёт: 0 — нет, 1 — вовсю
}
@group(0) @binding(0) var<uniform> frame: Frame;

/// Линейный цвет → sRGB
fn encoded(c: vec3<f32>) -> vec3<f32> {
    let high = 1.055 * pow(max(c, vec3(1e-6)), vec3(1.0 / 2.4)) - 0.055;
    return select(c * 12.92, high, c > vec3(0.0031308));
}

/// Цвет точки мира. На низкой графике итоговой обработки нет, и прозрачное с туманом смешиваются уже в цвете экрана
fn seen(c: vec3<f32>) -> vec3<f32> {
    if frame.finish > 0.0 { return c; }
    return encoded(clamp(c, vec3(0.0), vec3(1.0)));
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    let low = c * 0.0773993808;
    let high = pow(max(c * 0.9478672986 + 0.0521327014, vec3(0.0)), vec3(2.4));
    return select(low, high, c > vec3(0.04045));
}

/// Цвет неба в направлении d; ниже горизонта — как на горизонте
fn sky_color(d: vec3<f32>) -> vec3<f32> {
    let e = max(d.y, 0.0);
    let left = 1.0 - e * smoothstep(0.0, 0.055, e);
    let up = 1.0 - left * left * left;
    var c = mix(frame.horizon, frame.zenith, up);
    c.g *= 1.0 - 0.27 * (1.0 - smoothstep(0.06, 0.38, abs(frame.sun.y))) * 4.0 * up * (1.0 - up);
    let s = max(dot(d, frame.sun), 0.0);
    let s2 = s * s;
    let s4 = s2 * s2;
    let s8 = s4 * s4;
    let haze = (1.0 - e) * (1.0 - e);
    return min(c + frame.glow * ((s8 * s8 * s2 * 0.55 + s2 * 0.14) * haze), vec3(1.0));
}

/// Яркость дневного уровня неба 0…14 с учётом времени суток; глубоко под землёй темнее
fn sky_bright(level: f32) -> f32 {
    let e = clamp(level - (14.0 - frame.sky_level), 1.0, 14.0);
    return (0.03 + 0.97 * pow(e / 14.0, 1.1)) * mix(0.45, 1.0, clamp((level - 2.0) / 7.0, 0.0, 1.0));
}

/// Свет костров, факелов и лавы: тёплый, от времени суток не зависит
fn block_bright(level: f32) -> vec3<f32> {
    if level <= 0.0 { return vec3(0.0); }
    return frame.block_color * pow(min(level, 14.0) / 14.0, 1.6);
}

/// Свет огня в точке: из клетки или от предмета в чьей-то руке — что ярче
fn block_light(level: f32, at: vec3<f32>) -> vec3<f32> {
    var c = block_bright(level);
    for (var i = 0u; i < 4u; i++) {
        let h = frame.held[i];
        if h.w > 0.0 {
            let l = h.w - 2.0 * distance(at, h.xyz);
            if l > 0.0 { c = max(c, frame.held_color[i].rgb * pow(min(l, 14.0) / 14.0, 1.6)); }
        }
    }
    return c;
}

/// Прямое солнце теплее, рассеянный свет неба холоднее
fn day_tone(rgb: vec3<f32>, sky: f32, facing: f32, shadow: f32) -> vec3<f32> {
    let sun = frame.sun_visible * smoothstep(0.01, 0.23, frame.sun.y);
    let direct = smoothstep(-0.08, 0.42, facing) * smoothstep(8.0, 14.0, sky) * (1.0 - shadow);
    let low_sun = 1.0 - smoothstep(0.18, 0.85, frame.sun.y);
    let luma = dot(rgb, vec3(0.2126, 0.7152, 0.0722));
    let warm = rgb * vec3(0.19, 0.035, -0.14) + luma * vec3(0.065, 0.012, 0.0);
    let cool = rgb * vec3(-0.12, -0.025, 0.16) + luma * vec3(0.0, 0.025, 0.13);
    return rgb + mix(cool, warm * (1.0 + low_sun * 0.65), direct) * (sun * smoothstep(3.0, 9.0, sky) * (1.0 - frame.under));
}

/// Сколько воздуха между глазом и точкой, 0…1
fn scatter(dist: f32) -> f32 {
    let path = max(0.0, dist - 12.0);
    return (1.0 - exp(-path * path * 0.00034)) * frame.haze;
}

/// Дымка вдали. share — доля дневного света в точке: под землёй дымки нет
fn aerial(color: vec3<f32>, dist: f32, share: f32) -> vec3<f32> {
    let air = linear(mix(frame.horizon, frame.zenith, 0.42) * vec3(0.85, 0.96, 1.0));
    return mix(color, air, scatter(dist) * share);
}

/// Лава вокруг глаза: раскалённые красные и оранжевые пятна медленно переливаются
fn lava_glow(d: vec3<f32>) -> vec3<f32> {
    let t = frame.time * 0.32;
    let p = d * 2.6;
    let bend = sin(p.zxy * 1.7 + vec3(t, -t * 0.8, t * 1.2));
    let n = 0.5 + 0.25 * sin(p.x * 2.1 + bend.y * 1.6 + t) + 0.25 * sin(p.y * 2.7 - p.z * 1.9 + bend.x * 1.8 - t * 1.4);
    return mix(vec3(0.6, 0.04, 0.003), vec3(0.95, 0.165, 0.012), smoothstep(0.0, 1.0, n));
}

/// Туман цвета неба, в низинах — ещё и утренний: цвет и сколько его. at — от глаза
fn fog(at: vec3<f32>, dist: f32) -> vec4<f32> {
    let far = smoothstep(frame.fog_near, frame.fog_far, dist);
    if frame.lava > 0.0 { return vec4(lava_glow(at / max(dist, 1e-4)), far); }
    let low = frame.low_fog * (1.0 - smoothstep(frame.low_y - 4.0, frame.low_y + 6.0, at.y + frame.eye.y)) * (1.0 - exp(-dist * 0.015));
    let amount = max(far, low * (1.0 - frame.under));
    if amount <= 0.0 { return vec4(0.0); }
    return vec4(mix(linear(sky_color(at / max(dist, 1e-4))), frame.under_color, frame.under), amount);
}

/// Случайное 0…1 по номеру точки или клетки — целыми числами, поэтому одинаковое на всех картах
fn random(p: vec2<u32>) -> f32 {
    var v = p * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v ^= v >> vec2(16u);
    v.x += v.y * 1664525u;
    return f32((v.x ^ (v.x >> 16u)) >> 8u) / 16777216.0;
}
