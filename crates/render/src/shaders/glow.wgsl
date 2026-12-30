// Свечение ярких мест: выделить яркое и размыть в несколько приёмов, каждый раз мельче. Здесь же — размытие
// всего кадра, пока игрок просыпается.

struct Blur {
    step: vec2<f32>,    // шаг между отсчётами, доля картинки
    wide: f32,          // ширина размытия в шагах
    light: f32,         // во сколько раз ярче
}
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var smooth_dots: sampler;
@group(0) @binding(2) var<uniform> blur: Blur;

struct Full {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex fn full_vertex(@builtin(vertex_index) vertex: u32) -> Full {
    let p = vec2(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0);
    return Full(vec4(p, 0.0, 1.0), vec2(0.5 + 0.5 * p.x, 0.5 - 0.5 * p.y));
}

/// Насколько точка ярче 0,95
fn bright(at: vec2<i32>) -> vec3<f32> {
    let c = max(textureLoad(image, min(at, vec2<i32>(textureDimensions(image)) - 1), 0).rgb, vec3(0.0));
    let m = max(c.r, max(c.g, c.b));
    return c * (smoothstep(0.95, 1.7, m) * (m - 0.95) / max(m, 0.001));
}

@fragment fn bright_fragment(v: Full) -> @location(0) vec4<f32> {
    let at = vec2<i32>(v.clip.xy) * 2;
    return vec4((bright(at) + bright(at + vec2(1, 0)) + bright(at + vec2(0, 1)) + bright(at + vec2(1, 1))) * 0.25, 1.0);
}

fn dot_at(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(image, smooth_dots, uv, 0.0).rgb;
}

@fragment fn blur_fragment(v: Full) -> @location(0) vec4<f32> {
    let a = blur.step * 1.3846153846;
    let b = blur.step * 3.2307692308;
    return vec4(dot_at(v.uv) * 0.227027027 + (dot_at(v.uv + a) + dot_at(v.uv - a)) * 0.3162162162
        + (dot_at(v.uv + b) + dot_at(v.uv - b)) * 0.0702702703, 1.0);
}

/// Гауссово размытие любой ширины: отсчёты парами, между двумя точками сразу
@fragment fn soft_fragment(v: Full) -> @location(0) vec4<f32> {
    let k = -0.5 / max(blur.wide * blur.wide, 1e-4);
    var sum = dot_at(v.uv);
    var all = 1.0;
    let count = i32(min(blur.wide * 1.5, 40.0)) + 1;
    for (var i = 0; i < count; i++) {
        let n = f32(i) * 2.0 + 1.0;
        let a = exp(k * n * n);
        let b = exp(k * (n + 1.0) * (n + 1.0));
        let w = max(a + b, 1e-6);
        let d = blur.step * (n + b / w);
        sum += (dot_at(v.uv + d) + dot_at(v.uv - d)) * w;
        all += 2.0 * w;
    }
    return vec4(min(sum / all * blur.light, vec3(1.0)), 1.0);
}
