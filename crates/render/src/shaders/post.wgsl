// Итоговый проход: затенение в щелях, лучи солнца, свечение, плёночная кривая, цвета по времени суток, виньетка,
// шум против полос. Экрану — готовый sRGB.

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var depth: texture_depth_2d;
@group(1) @binding(2) var sun_map: texture_depth_2d;
@group(1) @binding(3) var glow_near: texture_2d<f32>;
@group(1) @binding(4) var glow_middle: texture_2d<f32>;
@group(1) @binding(5) var glow_wide: texture_2d<f32>;
@group(1) @binding(6) var smooth_dots: sampler;

@vertex fn full_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

/// До колена 0,6 — как есть, выше — мягкое плечо к единице: солнце и блики не выгорают в плоское белое
fn filmic(x: vec3<f32>) -> vec3<f32> {
    let s = 0.6 + 0.4 * (1.0 - exp((0.6 - x) / 0.4));
    return select(x, s, x >= vec3(0.6));
}

/// Что видно в этой точке: вправо, вверх, назад от глаза, блоков
fn spot(at: vec2<i32>) -> vec3<f32> {
    let q = (vec2<f32>(at) + 0.5) / frame.size * 2.0 - 1.0;
    return vec3(q.x * frame.tan.x, -q.y * frame.tan.y, -1.0) * (0.1 / max(textureLoad(depth, at, 0), 1e-6));
}

/// Разный порядок отсчётов у соседних точек, 0…1
fn jitter(at: vec2<f32>) -> f32 {
    return fract(52.982 * fract(dot(at, vec2(0.06711056, 0.00583715))));
}

/// Затенение в щелях и под предметами
fn contact(at: vec2<i32>) -> f32 {
    let count = i32(frame.ao);
    let p = spot(at);
    let far = -p.z;
    if count == 0 || far > 30.0 { return 0.0; }
    let end = vec2<i32>(frame.size);
    // Нормаль — по соседним точкам своей четвёрки
    let pair = min(at ^ vec2(1), end - 1);
    let turned = cross(spot(vec2(pair.x, at.y)) - p, spot(vec2(at.x, pair.y)) - p);
    let long = length(turned);
    if long < 1e-12 { return 0.0; }
    let normal = turned / long * -sign(dot(turned, p));
    let radius = min(84.0, 0.42 * frame.size.y / (far * frame.tan.y));
    let angle = jitter(vec2<f32>(at) + 0.5) * 1.3;
    var dir = vec2(cos(angle), sin(angle));
    var sum = 0.0;
    for (var i = 0; i < count; i++) {
        let t = (f32(i) + 0.5) / frame.ao;
        let q = at + vec2<i32>(round(dir * (1.5 + radius * t * t)));
        dir = mat2x2(-0.73737, 0.67549, -0.67549, -0.73737) * dir;
        if any(q < vec2(0)) || any(q >= end) { continue; }
        let delta = spot(q) - p;
        let dist = max(length(delta), 0.001);
        sum += max(0.0, (dot(normal, delta) - 0.008) / dist - 0.05) * (1.0 - smoothstep(0.18, 1.1, dist));
    }
    return min(0.48, sum * 1.85 / frame.ao) * (1.0 - smoothstep(14.0, 30.0, far));
}

/// Лучи солнца: сколько освещённого воздуха до первой видимой поверхности
fn shafts(at: vec2<i32>) -> vec3<f32> {
    let strength = frame.shade * (1.0 - frame.under);
    if strength < 0.001 { return vec3(0.0); }
    let p = spot(at);
    let q = (vec2<f32>(at) + 0.5) / frame.size * 2.0 - 1.0;
    let ray = normalize(frame.ahead + q.x * frame.right - q.y * frame.up);
    let toward = dot(ray, frame.sun);
    if toward <= -0.12 { return vec3(0.0); }
    let forward = smoothstep(-0.12, 1.0, toward);
    let start = frame.sun_matrix[3].xyz;
    let step_1 = (frame.sun_matrix * vec4(ray, 0.0)).xyz;
    let count = select(12, 24, frame.ao > 10.0);
    let stride = min(length(p), 18.0) / f32(count);
    let shift = jitter(vec2<f32>(at) + 0.5);
    let size = vec2<f32>(textureDimensions(sun_map));
    let last = vec2<i32>(size) - 1;
    var sum = 0.0;
    for (var i = 0; i < count; i++) {
        let d = (f32(i) + shift) * stride;
        let s = start + step_1 * d;
        let uv = vec2(s.x, -s.y) * 0.5 + 0.5;
        let map = textureLoad(sun_map, clamp(vec2<i32>(uv * size), vec2(0), last), 0);
        // В открытом поле рядом с лучом преград нет — остаётся слабая дымка
        let side = vec2(select(-0.032, 0.032, (i & 1) == 0), select(0.032, -0.032, (i & 2) == 0));
        let near = textureLoad(sun_map, clamp(vec2<i32>((uv + side) * size), vec2(0), last), 0);
        let edge = smoothstep(0.0, 0.015, near - s.z);
        sum += step(map, s.z) * (0.08 + 1.65 * edge) * (1.0 - smoothstep(4.0, 18.0, d));
    }
    let tint = mix(vec3(1.0, 0.52, 0.21), vec3(1.0, 0.85, 0.54), smoothstep(0.1, 0.8, frame.sun.y));
    return tint * (strength * forward * (0.004 + 0.015 * forward) * sum * stride);
}

@fragment fn post_fragment(@builtin(position) place: vec4<f32>) -> @location(0) vec4<f32> {
    var uv = place.xy / frame.screen;
    if frame.swim > 0.0 {
        // Всё плывёт волнами: вдоль и поперёк, с разной скоростью
        let t = frame.time;
        let wave = vec2(
            sin(uv.y * 7.0 + t * 5.3) + 0.5 * sin(uv.y * 15.0 - t * 7.1),
            sin(uv.x * 6.0 + t * 4.7) + 0.5 * sin(uv.x * 13.0 + t * 6.3),
        );
        // К краям волна слабеет: за кадром рисовать нечего
        let edge = smoothstep(vec2(0.0), vec2(0.09), uv) * smoothstep(vec2(0.0), vec2(0.09), 1.0 - uv);
        uv += wave * edge * vec2(0.026, 0.036) * frame.swim;
    }
    let at = vec2<i32>(uv * frame.size);
    var c: vec3<f32>;
    if all(frame.size == frame.screen) {
        c = textureLoad(scene, at, 0).rgb;
    } else {
        c = textureSampleLevel(scene, smooth_dots, uv, 0.0).rgb; // мир нарисован мельче экрана
    }
    if frame.finish <= 0.0 { return vec4(c, 1.0); } // уже в цвете экрана
    c *= 1.0 - contact(at);
    c += shafts(at);
    if frame.bloom > 0.0 {
        let glow = textureSampleLevel(glow_near, smooth_dots, uv, 0.0).rgb * 0.42
            + textureSampleLevel(glow_middle, smooth_dots, uv, 0.0).rgb * 0.73
            + textureSampleLevel(glow_wide, smooth_dots, uv, 0.0).rgb * 1.2;
        c += glow * frame.bloom / (1.0 + 0.55 * max(c, vec3(0.0)));
    }
    c = filmic(max(c, vec3(0.0)));
    c = mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, 0.96);
    c *= mix(vec3(1.0), vec3(1.05, 1.0, 0.92), frame.warm * 0.8) * mix(vec3(1.0), vec3(0.93, 0.98, 1.06), frame.cool * 0.8);
    let q = uv - 0.5;
    c *= 1.0 - 0.22 * smoothstep(0.15, 0.55, dot(q, q));
    c += (random(vec2<u32>(place.xy)) - 0.5) / 255.0;
    return vec4(encoded(max(c, vec3(0.0))), 1.0);
}
