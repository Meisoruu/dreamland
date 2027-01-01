// Чанки. Вершинных буферов нет: вершина сама берёт свою грань из общего хранилища.
// Раскладку битов задаёт crates/core/src/mesh/pack.rs, числа TILE_* и PAGE подставляет scene.rs.
//
// vertex_index / 4 — место в списке видимых страниц, остаток — угол. Запись списка: страница и номер чанка.

@group(1) @binding(0) var<storage, read> origins: array<vec2<i32>>;
@group(1) @binding(1) var<storage, read> list: array<u32>;
@group(1) @binding(2) var<storage, read> quads: array<vec4<u32>>;
@group(1) @binding(3) var tiles: texture_2d_array<f32>;
@group(2) @binding(0) var sun_map: texture_depth_2d;
@group(2) @binding(1) var mirror: texture_2d<f32>;
@group(2) @binding(2) var smooth_dots: sampler;

struct Place {
    quad: u32,
    corner: u32,
    chunk: vec2<i32>,
}

fn place(vertex: u32) -> Place {
    let slot = vertex >> 2u;
    let entry = list[slot / PAGE];
    return Place((entry & 0xfffffu) * PAGE + slot % PAGE, vertex & 3u, origins[entry >> 20u]);
}

fn byte(w: u32, k: u32) -> f32 {
    return f32((w >> (k * 8u)) & 255u);
}

struct Block {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec3<f32>,                         // от глаза
    @location(1) uv: vec2<f32>,                         // v — сверху вниз
    @location(2) light: vec3<f32>,                      // свет неба и блоков 0…14, затемнение грани
    @location(3) wet: f32,                              // глубина под водой; меньше нуля — не под водой
    @location(4) @interpolate(flat, either) tile: u32,  // сторона куба — с десятого бита, с тринадцатого — есть ли переход
    @location(5) @interpolate(flat, either) facing: f32, // насколько грань смотрит на солнце
    @location(6) sun_at: vec3<f32>,                     // место на карте тени
    @location(7) @interpolate(flat, either) near: vec3<u32>, // плитки вокруг, если грань переходит в соседние
}

/// Тень ищут чуть в стороне от грани, иначе грань затеняет сама себя
fn on_sun_map(at: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    return (frame.sun_matrix * vec4(at + normal * frame.sun_texel, 1.0)).xyz;
}

// Кубы: бит номер «сторона · 4 + угол» — координата угла. Стороны −x, +x, −y, +y, −z, +z
const CORNER_X = 0x{X}u;
const CORNER_Y = 0x{Y}u;
const CORNER_Z = 0x{Z}u;
const CORNER_U = 0x{U}u;
const CORNER_V = 0x{V}u;

/// Качание листвы и трав: смещение зависит только от места в мире, поэтому общие вершины соседей не расходятся
fn sway(w: vec3<f32>) -> vec3<f32> {
    let ph = frame.sway_time + dot(w.xz, vec2(0.37, 0.29)) + w.y * 0.21;
    let s = sin(ph) * 0.7 + sin(ph * 2.3 + 1.7) * 0.3;
    return vec3(frame.wind.x * s, 0.25 * length(frame.wind) * sin(ph * 1.7 + 0.5), frame.wind.y * s);
}

fn from_eye(chunk: vec2<i32>, at: vec3<f32>) -> vec3<f32> {
    let shift = vec2<f32>((chunk - frame.chunk) * 16);
    return vec3(at.x + shift.x, at.y, at.z + shift.y) - frame.eye;
}

fn in_world(chunk: vec2<i32>, at: vec3<f32>) -> vec3<f32> {
    return vec3(f32(chunk.x * 16) + at.x, at.y, f32(chunk.y * 16) + at.z);
}

fn shade(side: u32, ao: u32) -> f32 {
    if side == 6u { return 1.0; }
    let axis = side >> 1u;
    let face = select(select(0.86, select(0.5, 1.0, side == 3u), axis == 1u), 0.72, axis == 0u);
    return face * vec4(0.42, 0.6, 0.8, 1.0)[ao];
}

fn side_normal(side: u32) -> vec3<f32> {
    let sign = f32(side & 1u) * 2.0 - 1.0;
    return select(vec3(0.0), vec3(sign), vec3(side >> 1u) == vec3(0u, 1u, 2u));
}

fn cube(vertex: u32, leaves: bool) -> Block {
    let p = place(vertex);
    let q = quads[p.quad];
    var out: Block;
    out.clip = vec4(0.0, 0.0, 0.0, 1.0);
    if q.x == 0xffffffffu { return out; } // пустое место в конце страницы: все углы в одной точке
    let k = select(p.corner, (0x2031u >> (p.corner * 4u)) & 3u, (q.x & 0x40000000u) != 0u);
    let side = (q.x >> 15u) & 7u;
    let bit = side * 4u + k;
    let corner = (vec3(CORNER_X, CORNER_Y, CORNER_Z) >> vec3(bit)) & vec3(1u);
    let at = vec3<f32>(vec3(q.x & 15u, (q.x >> 8u) & 127u, (q.x >> 4u) & 15u) + corner);
    var rel = from_eye(p.chunk, at);
    if leaves && ((q.w >> (16u + k)) & 1u) != 0u {
        rel += sway(in_world(p.chunk, at)) * (1.0 - smoothstep(22.0, 39.0, length(rel)));
    }
    var uv = (vec2(CORNER_U, CORNER_V) >> vec2(bit)) & vec2(1u);
    let turns = (q.x >> 28u) & 3u;
    if (turns & 1u) != 0u { uv = vec2(1u - uv.y, uv.x); }
    if (turns & 2u) != 0u { uv = vec2(1u) - uv; }
    let sign = f32(side & 1u) * 2.0 - 1.0;
    let wet = (q.w >> 8u) & 255u;

    out.clip = frame.view_proj * vec4(rel, 1.0);
    out.at = rel;
    out.uv = vec2(0.01 + 0.98 * f32(uv.x), 0.99 - 0.98 * f32(uv.y));
    out.light = vec3(byte(q.y, k) / 12.0, byte(q.z, k) * (14.0 / 255.0), shade(side, (q.w >> (k * 2u)) & 3u));
    out.wet = select(-1.0, f32(wet) / 16.0 - f32(corner.y), wet != 0u);
    out.tile = ((q.x >> 18u) & 1023u) | (side << 10u) | ((q.x >> 31u) << 13u);
    out.facing = frame.sun[side >> 1u] * sign;
    out.sun_at = on_sun_map(rel, side_normal(side));
    if (q.x >> 31u) != 0u { out.near = quads[p.quad + 1u].yzw; }
    return out;
}

@vertex fn solid_vertex(@builtin(vertex_index) vertex: u32) -> Block { return cube(vertex, false); }
@vertex fn cutout_vertex(@builtin(vertex_index) vertex: u32) -> Block { return cube(vertex, true); }

struct Free {
    at: vec3<f32>,
    normal: vec3<f32>,
    light: vec3<f32>,
    info: u32,
}

fn free_corner(a: vec4<u32>, b: vec2<u32>, k: u32) -> vec3<f32> {
    let n = vec3(a[k], b[k >> 1u] >> ((k & 1u) * 16u), a[k] >> 16u) & vec3(65535u);
    return vec3<f32>(n) / vec3(2048.0, 512.0, 2048.0) - 1.0;
}

fn free(quad: u32, k: u32) -> Free {
    let a = quads[quad * 3u];
    let b = quads[quad * 3u + 1u];
    let info = quads[quad * 3u + 2u].y;
    let base = free_corner(a, b.xy, 0u);
    let across = cross(free_corner(a, b.xy, 1u) - base, free_corner(a, b.xy, 2u) - base);
    return Free(
        free_corner(a, b.xy, k),
        across / max(length(across), 1e-6),
        vec3(byte(b.z, k) / 12.0, byte(b.w, k) * (14.0 / 255.0), shade((info >> 10u) & 7u, (info >> (13u + k * 2u)) & 3u)),
        info,
    );
}

/// Веера листвы, трава, модели
@vertex fn detail_vertex(@builtin(vertex_index) vertex: u32) -> Block {
    let p = place(vertex);
    let more = quads[p.quad * 3u + 2u];
    var out: Block;
    out.clip = vec4(0.0, 0.0, 0.0, 1.0);
    if more.y == 0xffffffffu { return out; }
    let q = free(p.quad, p.corner);
    var rel = from_eye(p.chunk, q.at);
    let extra = byte(more.x, p.corner) / 255.0;
    if extra > 0.0 {
        let w = in_world(p.chunk, q.at);
        if (q.info & 0x200000u) != 0u {
            let ph = frame.sway_time * 6.5 + w.x + w.z;
            rel += frame.flutter * extra * vec3(0.15 * sin(ph), 0.28 * cos(ph * 1.71), 0.09 * cos(ph));
        } else {
            rel += sway(w) * extra * (1.0 - smoothstep(22.0, 39.0, length(rel)));
        }
    }
    let pick = (vec2(q.info) >> vec2(22u + p.corner, 26u + p.corner)) & vec2(1u);
    let uv = vec2<f32>((more.zw >> (pick * 16u)) & vec2(65535u)) / 65535.0;

    out.clip = frame.view_proj * vec4(rel, 1.0);
    out.at = rel;
    out.uv = vec2(uv.x, 1.0 - uv.y);
    out.light = q.light;
    out.wet = -1.0;
    out.tile = (q.info & 1023u) | 0x1800u; // шестая сторона — не куб
    out.facing = dot(q.normal, frame.sun);
    out.sun_at = on_sun_map(rel, q.normal);
    return out;
}

fn texel(uv: vec2<f32>, tile: u32) -> vec4<f32> {
    return textureLoad(tiles, vec2<i32>(clamp(uv * TILE_PX, vec2(0.0), vec2(TILE_PX - 1.0))), tile, 0);
}

/// Тень от солнца, 0…1: девять соседних точек карты
fn sun_shadow(p: vec3<f32>, facing: f32) -> f32 {
    if frame.shade <= 0.0 { return 0.0; }
    let far = abs(p.xy - frame.sun_matrix[3].xy); // от глаза, а не от середины карты: она отстаёт на долю блока
    let fade = 1.0 - smoothstep(0.76, 0.99, max(far.x, far.y));
    if fade <= 0.0 || p.z <= 0.0 || p.z >= 1.0 { return 0.0; }
    let at = vec2<i32>((vec2(p.x, -p.y) * 0.5 + 0.5) * vec2<f32>(textureDimensions(sun_map)));
    var blocked = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            blocked += step(p.z + 0.00014, textureLoad(sun_map, at + vec2(x, y), 0));
        }
    }
    return frame.shade * fade * mix(0.65, blocked / 9.0, smoothstep(0.0, 0.16, facing));
}

/// Угол по номеру клетки — дробная доля оборота целыми числами, чтобы вдали от начала мира точность не падала
fn phase(id: vec2<i32>, k: vec2<u32>) -> f32 {
    let turns = bitcast<vec2<u32>>(id) * k;
    return f32((turns.x + turns.y) >> 8u) * (6.2831853 / 16777216.0);
}

/// Солнечная сетка на дне и боках под водой: лучи, преломлённые рябью
fn caustics(v: Block, shadow: f32) -> f32 {
    let sun = frame.sun_visible * smoothstep(0.01, 0.38, frame.sun.y) * (1.0 - shadow);
    var strength = sun * smoothstep(1.5, 9.0, v.light.x) * smoothstep(0.0, 0.12, v.wet)
        * (1.0 - smoothstep(3.0, 11.0, v.wet)) * (1.0 - smoothstep(12.0, 30.0, length(v.at)));
    if strength < 0.005 { return 0.0; }
    let t = frame.time;
    let side = (v.tile >> 10u) & 7u;
    var ray = frame.sun.xz / sqrt(0.78 + frame.sun.y * frame.sun.y);
    if side != 3u {
        // Рассеянный свет на стенках даже при отвесном солнце
        let n = side_normal(side).xz;
        ray += n * max(0.0, 0.56 - dot(ray, n));
        strength *= 0.66;
    }
    // Один отсчёт в центре точки плитки. Ось поперёк грани не округляем
    let w = in_world(frame.chunk, v.at + frame.eye);
    let spot = select((floor(w * TILE_PX) + 0.5) / TILE_PX, w, vec3(side >> 1u) == vec3(0u, 1u, 2u));
    var p = (spot.xz + (v.wet + w.y - spot.y) * ray) * 1.32;
    p += 0.16 * sin(p.yx * 2.7 + t * 1.45) + 0.07 * sin(p * 5.2 - p.yx * 1.7 - t * 1.9);
    let cell = floor(p);
    let local = p - cell;
    var first = 9.0;
    var second = 9.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let id = vec2<i32>(cell) + vec2(i, j);
            let turn = vec2(phase(id, vec2(0xc608454cu, 0x8a0705c0u)), phase(id, vec2(0xc632c22bu, 0x399d523du)));
            let d = vec2(f32(i), f32(j)) + 0.5 + 0.36 * sin(turn + t * vec2(0.95, 1.18)) - local;
            let r = dot(d, d);
            second = min(second, max(first, r));
            first = min(first, r);
        }
    }
    let band = 1.0 - smoothstep(0.015, 0.17, sqrt(second) - sqrt(first));
    return strength * floor(band * 4.0 + 0.5) * 0.25;
}

fn lit(v: Block, texture: vec3<f32>) -> vec4<f32> {
    let base = texture * v.light.z;
    let tile = v.tile & 1023u;
    let shadow = sun_shadow(v.sun_at, v.facing);
    var color = base * frame.light * sky_bright(v.light.x);
    color *= 1.0 - vec3(0.55, 0.48, 0.36) * (shadow * smoothstep(5.0, 13.0, v.light.x));
    color = day_tone(color, v.light.x, v.facing, shadow);
    if v.wet > 0.0 {
        color *= mix(vec3(1.0), vec3(0.48, 0.87, 1.0), frame.under * smoothstep(0.0, 4.0, v.wet));
        color *= 1.0 + vec3(0.85, 1.25, 1.45) * caustics(v, shadow);
    }
    color = max(color, base * block_light(v.light.y, v.at));
    if tile == TILE_FLAME || tile == TILE_EMBER {
        color = max(color, base * vec3(select(2.15, 4.2, tile == TILE_FLAME), 1.65, 0.72) * frame.flicker);
    } else if tile >= TILE_LAVA && tile <= TILE_LAVA_THIN {
        let p = floor(v.uv * 16.0);
        let heat = sin(p.x * 0.73 + cos(p.y * 0.6 + floor(frame.time * 5.0) * 0.2) * 2.0);
        color = max(color, base * vec3(1.92 + 0.38 * heat, 1.17 + 0.45 * heat, 0.62));
    }
    let dist = length(v.at);
    color = aerial(color, dist, clamp(v.light.x / 7.0, 0.0, 1.0)); // под землёй дымки нет
    let air = fog(v.at, dist);
    return vec4(mix(seen(color), seen(air.rgb), air.a), 1.0);
}

// Плавный переход между землёй и камнем. Вес соседних блоков растёт к краю грани и на самом краю равен своему, поэтому
// с обеих сторон стыка выходит одно и то же. Шум по месту в мире изгибает границу, зерно рассыпает её на точки рисунка
const BEND = 0.45;
const KNOTS = 4.0;     // узлов шума на блок
const COARSE = 0.2;    // зерно: точки по две и по одной
const FINE = 0.1;
const SOFT = 0.36;     // ширина самого перехода
const VEIN = 1.8;      // руда не уступает камню: иначе одиночный уголь в стене не разглядеть

/// Плитка соседа: 0–3 — слева, справа, сверху, снизу, дальше углы. 1023 — переходить не к чему
fn beside(v: Block, k: u32) -> u32 {
    return (v.near[k / 3u] >> (k % 3u * 10u)) & 1023u;
}

/// Случайное число от −1 до 1 для клетки
fn chance(cell: vec2<i32>, seed: u32) -> f32 {
    let k = bitcast<vec2<u32>>(cell) * vec2(0x9e3779b1u, 0x85ebca77u);
    var h = k.x ^ k.y ^ (seed * 0xc2b2ae3du);
    h = (h ^ (h >> 15u)) * 0xd168aaadu;
    h = (h ^ (h >> 13u)) * 0xaf723597u;
    return f32((h ^ (h >> 14u)) >> 8u) / 8388608.0 - 1.0;
}

fn merged(v: Block) -> vec3<f32> {
    // Место на грани по точкам рисунка, ближняя четверть и четыре блока, которые в ней сходятся
    let spot = (floor(clamp((v.uv - 0.01) / 0.98, vec2(0.0), vec2(0.9999)) * TILE_PX) + 0.5) / TILE_PX;
    let far = select(vec2(0u), vec2(1u), spot > vec2(0.5));
    let part = abs(spot - 0.5);
    let four = vec4(v.tile & 1023u, beside(v, far.x), beside(v, 2u + far.y), beside(v, 4u + far.x + 2u * far.y));
    var share = vec4((1.0 - part.x) * (1.0 - part.y), part.x * (1.0 - part.y), (1.0 - part.x) * part.y, part.x * part.y);
    share = select(share, vec4(0.0), four == vec4(1023u));
    if share.y + share.z == 0.0 { share.w = 0.0; } // блок наискосок, до которого по этой плоскости не дойти
    share /= share.x + share.y + share.z + share.w;

    // Место в плоскости грани: от угла чанка, где глаз, дальше — целые клетки, чтобы вдали от начала мира точность не падала
    let axis = (v.tile >> 11u) & 3u;
    let p = v.at + frame.eye;
    let flat_at = select(select(p.xy, p.xz, axis == 1u), p.zy, axis == 0u);
    let home = 16 * select(select(vec2(frame.chunk.x, 0), frame.chunk, axis == 1u), vec2(frame.chunk.y, 0), axis == 0u);
    let point = floor(flat_at * TILE_PX);
    let knot = (point + 0.5) * (KNOTS / TILE_PX);
    let cell = vec2<i32>(floor(knot)) + home * i32(KNOTS);
    let bend = smoothstep(vec2(0.0), vec2(1.0), knot - floor(knot));
    let small = vec2<i32>(point) + home * i32(TILE_PX);

    var height = vec4(-9.0);
    var total = vec4(1.0);
    for (var i = 0u; i < 4u; i++) {
        if share[i] <= 0.0 { continue; }
        let tile = four[i];
        total[i] = dot(share, select(vec4(0.0), vec4(1.0), four == vec4(tile)));
        let low = mix(chance(cell, tile), chance(cell + vec2(1, 0), tile), bend.x);
        let high = mix(chance(cell + vec2(0, 1), tile), chance(cell + vec2(1, 1), tile), bend.x);
        let grain = COARSE * chance(small >> vec2(1u), tile + 1024u) + FINE * chance(small, tile + 2048u);
        let ore = tile == TILE_COAL_ORE || (tile >= TILE_COPPER_ORE && tile <= TILE_ABYSS_ORE) || tile == TILE_DIAMOND_ORE;
        height[i] = total[i] * (1.0 + BEND * mix(low, high, bend.y) + grain) * select(1.0, VEIN, ore);
    }
    let top = max(max(height.x, height.y), max(height.z, height.w));
    var color = vec3(0.0);
    var sum = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let k = max(height[i] - top + SOFT, 0.0) * share[i] / total[i];
        if k <= 0.0 { continue; }
        color += k * texel(v.uv, four[i]).rgb;
        sum += k;
    }
    return color / sum;
}

/// Сплошные грани — без discard: закрытое карта отбрасывает, не считая
@fragment fn solid_fragment(v: Block) -> @location(0) vec4<f32> {
    if (v.tile & 0x2000u) != 0u { return lit(v, merged(v)); }
    return lit(v, texel(v.uv, v.tile & 1023u).rgb);
}

@fragment fn cutout_fragment(v: Block) -> @location(0) vec4<f32> {
    let t = texel(v.uv, v.tile & 1023u);
    if t.a < 0.5 { discard; }
    return lit(v, t.rgb);
}

/// Карта тени: у листвы и моделей закрывают только непрозрачные точки
@fragment fn alpha_fragment(v: Block) {
    if texel(v.uv, v.tile & 1023u).a < 0.5 { discard; }
}

struct Water {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) light: vec3<f32>,
    @location(3) aux: vec2<f32>,                        // глубина и близость берега, 0…1
    @location(4) @interpolate(flat, either) normal: vec3<f32>,
    @location(5) @interpolate(flat, either) tile: u32,
}

/// Две бегущие волны на воде и насколько они стихают у берега
fn wave_phase(p: vec2<f32>) -> vec2<f32> {
    return vec2(dot(p, vec2(1.2, 0.55)) + frame.time * 1.55, dot(p, vec2(-0.7, 1.8)) - frame.time * 1.9);
}
fn calm(shore: f32) -> f32 {
    return 1.0 - smoothstep(0.04, 0.5, shore);
}

@vertex fn water_vertex(@builtin(vertex_index) vertex: u32) -> Water { return liquid(vertex, false); }
@vertex fn ice_vertex(@builtin(vertex_index) vertex: u32) -> Water { return liquid(vertex, true); }

/// Вода и лёд лежат в одном списке, рисуются порознь
fn liquid(vertex: u32, ice: bool) -> Water {
    let p = place(vertex);
    let more = quads[p.quad * 3u + 2u];
    var out: Water;
    out.clip = vec4(0.0, 0.0, 0.0, 1.0);
    if more.y == 0xffffffffu || ((more.y & 1023u) == TILE_ICE) != ice { return out; }
    let q = free(p.quad, p.corner);
    let aux = vec2(byte(more.x, p.corner), byte(more.z, p.corner)) / 255.0;
    let w = in_world(p.chunk, q.at);
    let phase = wave_phase(w.xz);
    var at = q.at;
    at.y += (sin(phase.x) * 0.026 + sin(phase.y) * 0.014) * calm(aux.y) * smoothstep(0.0, 0.2, fract(at.y));
    let rel = from_eye(p.chunk, at);
    let bit = ((q.info >> 10u) & 7u) * 4u + p.corner;
    let uv = vec2<f32>((vec2(CORNER_U, CORNER_V) >> vec2(bit)) & vec2(1u));

    out.clip = frame.view_proj * vec4(rel, 1.0);
    out.at = rel;
    out.uv = vec2(0.01 + 0.98 * uv.x, 0.99 - 0.98 * uv.y);
    out.light = q.light;
    out.aux = aux;
    out.normal = q.normal;
    out.tile = q.info & 1023u;
    return out;
}

/// Цвет воды по её глубине и насколько она закрывает дно
fn water_body(deep: f32) -> vec4<f32> {
    return vec4(mix(vec3(0.026, 0.46, 0.48), vec3(0.009, 0.118, 0.255), deep), mix(0.35, 0.94, deep));
}

/// Лёд: белые прожилки плотные, между ними видно насквозь. Сверху сквозь него ещё и темнеет вода
@fragment fn ice_fragment(v: Water) -> @location(0) vec4<f32> {
    let dist = length(v.at);
    let to_eye = -v.at / max(dist, 1e-4);
    let n = v.normal;
    // Плитка в каждой клетке повёрнута по-своему: трещины не складываются в узор
    let cell = frame.chunk.xyx * 16 * vec3(1, 1, 0) + vec3<i32>(floor((v.at + frame.eye - v.normal * 0.01).xzy));
    let h = u32(random(bitcast<vec2<u32>>(cell.xy + cell.z * vec2(31, 17))) * 64.0);
    var uv = select(v.uv, v.uv.yx, (h & 1u) != 0u);
    uv = select(uv, 1.0 - uv, vec2((h & 2u) != 0u, (h & 4u) != 0u));
    // Трещина — в одной клетке из восьми; в остальных почти ровный лёд: один рисунок в каждой клетке похож на обои
    var texture = texel(uv, TILE_ICE).rgb;
    texture = select(mix(vec3(0.39, 0.655, 0.865), min(texture, vec3(0.43, 0.69, 0.88)), 0.3), min(texture, vec3(0.74, 0.89, 0.97)), h < 8u);
    // Мутные пятна на несколько блоков, точками той же величины, что у плитки
    let spot = (floor((v.at + frame.eye).xzy * TILE_PX - v.normal.xzy * 0.1) + 0.5) / (TILE_PX * 4.0);
    let q = spot.xy + spot.z * vec2(0.7, 1.3);
    let knot = floor(q);
    let t = smoothstep(vec2(0.0), vec2(1.0), q - knot);
    let k = bitcast<vec2<u32>>(vec2<i32>(knot) + frame.chunk * 4);
    let low = mix(random(k), random(k + vec2(1u, 0u)), t.x);
    let frost = smoothstep(0.35, 0.9, mix(low, mix(random(k + vec2(0u, 1u)), random(k + vec2(1u, 1u)), t.x), t.y));
    texture = mix(texture, vec3(0.78, 0.9, 1.0), 0.12 + 0.3 * frost);
    let light = max(frame.light * sky_bright(v.light.x), block_light(v.light.y, v.at));
    let vein = max(smoothstep(0.55, 0.9, texture.r), 0.55 * frost);
    // Снизу лёд светится: солнце проходит насквозь
    var body = texture * light * select(v.light.z, 1.0, n.y < -0.5);
    body *= mix(vec3(1.0), vec3(0.55, 0.88, 1.0), frame.under);
    var alpha = mix(select(0.52, 0.42, n.y < -0.5), 0.86, vein);
    if n.y > 0.5 {
        let water = water_body(smoothstep(0.0, 0.75, v.aux.x));
        let share = (1.0 - alpha) * water.a * smoothstep(0.0, 0.06, v.aux.x);
        body = (body * alpha + water.rgb * light * share) / (alpha + share);
        alpha += share;
        let fresnel = 0.03 + 0.5 * pow(max(1.0 - clamp(dot(n, to_eye), 0.0, 1.0), 1e-5), 3.0);
        let r = reflect(-to_eye, n);
        let spec = max(dot(r, frame.sun), 1e-5);
        let glint = pow(spec, 90.0) * 0.5 * frame.sun_visible * smoothstep(6.0, 13.0, v.light.x);
        body = mix(body, linear(sky_color(r)) * smoothstep(1.0, 12.0, v.light.x), fresnel) + linear(frame.sun_color) * glint;
        alpha = mix(alpha, 1.0, fresnel);
    }
    let air = fog(v.at, dist);
    return vec4(seen(mix(aerial(body, dist, 1.0), air.rgb, air.a)), alpha);
}

@fragment fn water_fragment(v: Water, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let dist = length(v.at);
    let to_eye = -v.at / max(dist, 1e-4);
    var n = select(-v.normal, v.normal, dot(v.normal, to_eye) >= 0.0);
    let water = water_body(smoothstep(0.0, 0.75, v.aux.x));
    let light = max(frame.light * sky_bright(v.light.x), block_light(v.light.y, v.at));
    var body = water.rgb * v.light.z * light * (0.92 + texel(v.uv, v.tile & 1023u).b * 0.17);
    var alpha = water.a;
    if !front {
        body *= 0.85;
        alpha = 0.66;
    } else if n.y > 0.5 {
        let p = in_world(frame.chunk, v.at + frame.eye).xz;
        let t = frame.time;
        let amp = 0.085 * (1.0 - smoothstep(18.0, 64.0, dist));
        var g = vec2(
            cos(p.x * 1.3 + p.y * 0.4 + t * 1.2) * 0.6 + cos(p.x * 2.7 - p.y * 1.9 - t * 1.9) * 0.3 + cos(p.x * 5.1 + p.y * 3.3 + t * 2.7) * 0.1,
            cos(p.y * 1.5 - p.x * 0.3 + t) * 0.6 + cos(p.y * 2.9 + p.x * 1.7 + t * 1.6) * 0.3 + cos(p.y * 4.7 - p.x * 3.9 - t * 2.3) * 0.1);
        g += 0.17 * vec2(sin(dot(p, vec2(9.4, 12.3)) + t * 3.8), cos(dot(p, vec2(14.5, -8.7)) - t * 3.2));
        // Наклон самих волн: грань о нём не знает, она сдвинута уже после сборки
        let tilt = cos(wave_phase(p)) * vec2(0.026, 0.014) * calm(v.aux.y);
        n = normalize(n - vec3(tilt.x * 1.2 - tilt.y * 0.7, 0.0, tilt.x * 0.55 + tilt.y * 1.8));
        n = normalize(n + vec3(g.x * amp, 0.0, g.y * amp));
        let fresnel = 0.055 + 0.89 * pow(max(1.0 - clamp(dot(n, to_eye), 0.0, 1.0), 1e-5), 2.85);
        var r = reflect(-to_eye, n);
        r.y = abs(r.y);
        var sky = linear(sky_color(r)) * smoothstep(1.0, 12.0, v.light.x);
        var cover = 0.0;
        if abs(v.at.y - frame.mirror_y) < 0.09 {
            // Берег, снятый снизу из-под воды; рябь сдвигает отражение
            let q = frame.mirror_matrix * vec4(v.at.x, frame.mirror_y, v.at.z, 1.0);
            let uv = vec2(0.5) + vec2(0.5, -0.5) * q.xy / max(q.w, 0.001) + n.xz * vec2(0.085, -0.24);
            let image = textureSampleLevel(mirror, smooth_dots, uv, 0.0);
            let edge = min(uv, 1.0 - uv);
            cover = image.a * smoothstep(0.0, 0.035, min(edge.x, edge.y));
            sky = mix(sky, min(image.rgb, vec3(1.0)), cover);
        }
        let spec = max(dot(r, frame.sun), 1e-5);
        let glint = (pow(spec, 650.0) * 3.6 + pow(spec, 55.0) * 0.23) * frame.sun_visible
            * (1.0 - cover) * smoothstep(6.0, 13.0, v.light.x) * (1.0 - smoothstep(30.0, 80.0, dist));
        body = mix(body, sky, fresnel) + linear(frame.sun_color) * glint;
        alpha = mix(alpha * (1.0 - 0.42 * v.aux.y), 1.0, fresnel);
    }
    let air = fog(v.at, dist);
    return vec4(seen(mix(aerial(body, dist, 1.0), air.rgb, air.a)), alpha);
}
