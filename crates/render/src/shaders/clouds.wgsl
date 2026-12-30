// Облака. Вершинных буферов нет: грани непустых клеток — в списке, высоту даёт таблица плотности «было — стало».
// Сначала рисуется глубина, потом цвет: видна только ближняя поверхность облака.

struct Clouds {
    origin: vec3<f32>,  // угол сетки от глаза; y — основание слоя
    cell: f32,
    color: vec3<f32>,   // sRGB
    alpha: f32,         // от прошлого снимка к следующему
    fog_near: f32,
    fog_far: f32,
    n: u32,
    spare: f32,
}
@group(1) @binding(0) var<uniform> clouds: Clouds;
@group(1) @binding(1) var<storage, read> density: array<u32>;
@group(1) @binding(2) var<storage, read> faces: array<u32>;

const MIDDLE = {MIDDLE};
const HALF = {HALF};

fn mass(c: vec2<i32>) -> f32 {
    let n = i32(clouds.n);
    if any(c < vec2(0)) || any(c >= vec2(n)) { return 0.0; }
    let v = density[u32(c.y * n + c.x)];
    return mix(f32(v & 255u), f32((v >> 8u) & 255u), clouds.alpha) / 255.0;
}
fn top(k: f32) -> f32 { return MIDDLE + HALF * k * (1.0 + 1.65 * k); }
fn bottom(k: f32) -> f32 { return MIDDLE - HALF * 0.7 * k; }

struct Puff {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) at: vec3<f32>,                         // от глаза
    @location(1) @interpolate(flat, either) inside: vec2<f32>,  // плотность и сколько облака стоит на пути солнца
    @location(2) @interpolate(flat, either) kind: u32,
}

@vertex fn cloud_vertex(@builtin(vertex_index) vertex: u32) -> Puff {
    let face = faces[vertex >> 2u];
    let kind = face >> 16u;
    let a = vec2<i32>(vec2(face & 255u, (face >> 8u) & 255u)) - 1;
    var b = a;
    let u = f32(vertex & 1u);
    let v = f32((vertex >> 1u) & 1u);
    var p = vec2<f32>(a);
    if kind < 2u {
        p += vec2(u, v);
    } else if kind < 4u {
        b.x += 1;
        p += vec2(1.0, u);
    } else {
        b.y += 1;
        p += vec2(u, 1.0);
    }
    let ha = mass(a);
    let hb = mass(b);
    var y = 0.0;
    if kind < 2u {
        if ha < 0.004 { p = vec2<f32>(a) + 0.5; } // пустая клетка — точка
        y = select(bottom(ha), top(ha), kind == 0u);
    } else if (kind & 1u) == 0u {
        y = mix(min(top(ha), top(hb)), max(top(ha), top(hb)), v);
    } else {
        y = mix(min(bottom(ha), bottom(hb)), max(bottom(ha), bottom(hb)), v);
    }
    let source = select(b, a, ha > hb);
    let ray = frame.sun.xz / max(length(frame.sun.xz), 1e-4);
    let way = 0.64 * mass(source + vec2<i32>(round(ray))) + 0.36 * mass(source + vec2<i32>(round(ray * 2.2)));
    let at = clouds.origin + vec3(p.x * clouds.cell, y, p.y * clouds.cell);
    return Puff(frame.view_proj * vec4(at, 1.0), at, vec2(max(ha, hb), way), kind);
}

/// Вплотную к глазам облако тает, а не закрывает экран
fn thick(dist: f32) -> f32 {
    return 0.88 * smoothstep(2.0, 16.0, dist) * (1.0 - smoothstep(clouds.fog_far * 0.85, clouds.fog_far, dist));
}

@fragment fn cloud_depth(v: Puff) {
    if thick(length(v.at)) < 0.4 { discard; }
}

@fragment fn cloud_fragment(v: Puff) -> @location(0) vec4<f32> {
    let dist = max(length(v.at), 1e-4);
    let dir = v.at / dist;
    let axis = select(select(vec3(0.0, 0.0, 1.0), vec3(1.0, 0.0, 0.0), v.kind < 4u), vec3(0.0, 1.0, 0.0), v.kind < 2u);
    let facing = max(0.0, dot(axis * -sign(dot(axis, v.at)), frame.sun));
    let height = smoothstep(57.4, 63.0, v.at.y - clouds.origin.y);
    let light = clamp(0.14 + 0.48 * height + 0.48 * facing + 0.35 * (1.0 - v.inside.x) - 0.24 * v.inside.y, 0.0, 1.0);
    let warm = (1.0 - smoothstep(0.03, 0.4, abs(frame.sun.y))) * frame.sun_visible;
    let rim = pow(max(dot(dir, frame.sun), 1e-5), 6.0) * (1.0 - 0.72 * v.inside.x);
    let shade = mix(vec3(0.53, 0.63, 0.83), vec3(0.39, 0.21, 0.54), warm);
    let side = select(select(0.94, 0.9, v.kind < 4u), select(0.72, 1.0, v.kind == 0u), v.kind < 2u);
    var c = linear(clouds.color) * mix(shade, vec3(1.17, 1.09, 1.0), light) * side;
    c += frame.sun_visible * (rim * 0.75 + facing * 0.19) * mix(vec3(1.0), vec3(1.0, 0.46, 0.16), warm);
    c = mix(c, linear(sky_color(dir)), smoothstep(clouds.fog_near, clouds.fog_far, dist) * 0.85);
    return vec4(seen(c), thick(dist));
}
