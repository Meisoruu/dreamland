// Небо — после всего непрозрачного, на дальней плоскости: закрашиваются только видимые точки.

struct Ray {
    @builtin(position) clip: vec4<f32>,
    @location(0) dir: vec3<f32>,
}

@vertex fn sky_vertex(@builtin(vertex_index) vertex: u32) -> Ray {
    let p = vec2(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0);
    return Ray(vec4(p, 0.0, 1.0), frame.ahead + p.x * frame.right + p.y * frame.up);
}

/// Кратеры луны, 4 × 4 клетки. Раньше их выбирал случайный синус, и узор зависел от видеокарты; это узор RTX 3050
const CRATERS = 0x6546u;

struct Disc {
    inside: f32,
    halo: f32,
    at: vec2<f32>,
}

/// Квадратный диск вокруг направления c; size — полуразмер в тангенсах
fn disc(d: vec3<f32>, c: vec3<f32>, size: f32) -> Disc {
    let across = normalize(vec3(-c.y, c.x, 0.0) + vec3(0.0, 1e-6, 0.0));
    let cd = max(dot(d, c), 0.05);
    let q = vec2(dot(d, across), dot(d, cross(c, across))) / cd;
    let r = max(abs(q.x), abs(q.y));
    let soft = fwidth(r) + 1e-5;
    let seen = step(0.0501, cd);
    return Disc(seen * (1.0 - smoothstep(size - soft, size + soft, r)), seen * exp(-length(q) / size * 0.55) * cd, q);
}

/// Плавный шум по клеткам 1 × 1
fn sky_noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let k = p - cell;
    let f = k * k * (3.0 - 2.0 * k);
    let i = bitcast<vec2<u32>>(vec2<i32>(cell));
    let low = mix(random(i), random(i + vec2(1u, 0u)), f.x);
    return mix(low, mix(random(i + vec2(0u, 1u)), random(i + vec2(1u, 1u)), f.x), f.y);
}

@fragment fn sky_fragment(ray: Ray) -> @location(0) vec4<f32> {
    let d = normalize(ray.dir);
    if frame.lava > 0.0 { return vec4(seen(lava_glow(d)), 1.0); }
    var c = linear(sky_color(d));
    let dusk = 1.0 - smoothstep(0.03, 0.36, abs(frame.sun.y));
    let toward = max(dot(frame.sun, d), 1e-5);
    c += vec3(0.72, 0.24, 0.045) * (dusk * frame.sun_visible * pow(toward, 42.0) * smoothstep(0.0, 0.09, d.y));
    if frame.wisps > 0.0 && d.y > 0.015 {
        let p = d.xz / (d.y + 0.095) * vec2(1.35, 3.6) + vec2(frame.time * 0.026, 0.0);
        let density = sky_noise(p) * 0.55 + sky_noise(p * 2.25) * 0.3 + sky_noise(p * 5.1) * 0.15;
        let veil = smoothstep(0.46, 0.82, density) * smoothstep(0.015, 0.14, d.y) * (1.0 - smoothstep(0.32, 0.85, d.y));
        c = mix(c, mix(vec3(0.92, 0.96, 1.0), vec3(1.0, 0.46, 0.24), dusk), veil * 0.4 * frame.sun_visible);
    }
    let above = smoothstep(-0.02, 0.03, d.y);
    let sun = disc(d, frame.sun, 0.07);
    c += linear(frame.sun_color) * ((sun.inside * 3.0 + sun.halo * 0.22) * frame.sun_visible * above);
    let moon = disc(d, -frame.sun, 0.045);
    let cell = vec2<u32>(clamp((moon.at / 0.045 * 0.5 + 0.5) * 4.0, vec2(0.0), vec2(3.0)));
    let crater = f32((CRATERS >> (cell.y * 4u + cell.x)) & 1u);
    c += vec3(0.78, 0.82, 0.95) * ((moon.inside * (1.15 - 0.3 * crater) + moon.halo * 0.05) * frame.moon_visible * above);
    return vec4(seen(c), 1.0);
}

struct Star {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat, either) light: f32,
}

/// Звезда — кружок в пару точек экрана; небо поворачивается вместе с солнцем
@vertex fn star_vertex(@builtin(vertex_index) vertex: u32, @location(0) star: vec4<f32>) -> Star {
    let turn = frame.sun.xy / max(length(frame.sun.xy), 1e-4);
    let d = vec3(star.x * turn.x - star.y * turn.y, star.x * turn.y + star.y * turn.x, star.z);
    let seed = star.w;
    let corner = vec2(f32(vertex & 1u), f32(vertex >> 1u)) - 0.5;
    let q = frame.view_proj * vec4(d, 1.0);
    let size = (1.3 + 1.2 * fract(seed * 3.7)) * frame.dots;
    let twinkle = 0.8 + 0.2 * sin(frame.time * (0.5 + seed * 1.2) + seed * 40.0);
    var out: Star;
    out.clip = vec4(q.xy + corner * size * 2.0 / frame.size * q.w, 0.0, q.w);
    out.at = corner;
    out.light = frame.stars * twinkle * (0.45 + 0.55 * fract(seed * 7.31)) * smoothstep(-0.02, 0.12, d.y);
    return out;
}

@fragment fn star_fragment(v: Star) -> @location(0) vec4<f32> {
    return vec4(vec3(1.0), v.light * (1.0 - smoothstep(0.25, 0.5, length(v.at))));
}
