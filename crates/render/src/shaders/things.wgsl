// Предметы поверх мира: инструменты, добыча, звери, частицы. У каждого — своё место, цвет и кусок картинки.

struct Thing {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) more: vec4<f32>,   // доля света «как у руки», доля тумана, порог прозрачности, доля дымки
}

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var dots: sampler;

@vertex fn thing_vertex(
    @location(0) p: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) shade: vec3<f32>,
    @location(4) x: vec4<f32>, @location(5) y: vec4<f32>, @location(6) z: vec4<f32>,
    @location(7) color: vec4<f32>, @location(8) spot: vec4<f32>, @location(9) more: vec4<f32>,
) -> Thing {
    let q = vec4(p, 1.0);
    let at = vec3(dot(x, q), dot(y, q), dot(z, q));
    let n = vec3(dot(x.xyz, normal), dot(y.xyz, normal), dot(z.xyz, normal));
    return Thing(frame.view_proj * vec4(at, 1.0), at, n, spot.xy + uv * spot.zw, vec4(color.rgb * shade, color.a), more);
}

/// Свет руки: солнце слева-сверху и отсвет неба и земли
fn hand_light(normal: vec3<f32>) -> vec3<f32> {
    let n = normal / max(length(normal), 1e-6);
    let sun = vec3(1.0, 0.8796224, 0.7083758) * max(dot(n, vec3(-0.4574957, 0.7624929, 0.4574957)), 0.0);
    let round = mix(vec3(1.0, 0.7230551, 0.5906188), vec3(0.8713671, 0.9301109, 1.0), 0.5 * n.y + 0.5);
    return (sun + round) * 0.6684508; // 2,1 / π
}

fn paint(v: Thing) -> vec4<f32> {
    let t = textureSampleLevel(picture, dots, v.uv, 0.0);
    if t.a < v.more.z { discard; }
    return vec4(t.rgb * v.color.rgb * mix(vec3(1.0), hand_light(v.normal), v.more.x), t.a * v.color.a);
}

/// Дымка и туман — как у блоков рядом: иначе зверь вдали выделялся бы тёмным пятном
@fragment fn thing_fragment(v: Thing) -> @location(0) vec4<f32> {
    let c = paint(v);
    let dist = length(v.at);
    let air = fog(v.at, dist);
    return vec4(mix(seen(aerial(c.rgb, dist, v.more.w)), seen(air.rgb), air.a * v.more.y), c.a);
}

/// Свечение прибавляется к тому, что за ним, поэтому дымка и туман его гасят, а не закрашивают
@fragment fn glow_fragment(v: Thing) -> @location(0) vec4<f32> {
    let c = paint(v);
    let dist = length(v.at);
    let left = (1.0 - scatter(dist) * v.more.w) * (1.0 - fog(v.at, dist).a * v.more.y);
    return vec4(seen(c.rgb) * left, c.a);
}

/// Крупный план: рука и фигурка — сразу на экран, без тумана и плёночной кривой
@fragment fn close_fragment(v: Thing) -> @location(0) vec4<f32> {
    let c = paint(v);
    return vec4(encoded(clamp(c.rgb, vec3(0.0), vec3(1.0))), c.a);
}

struct Line {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex fn line_vertex(@location(0) at: vec3<f32>, @location(1) color: vec4<f32>) -> Line {
    return Line(frame.view_proj * vec4(at, 1.0), color);
}

@fragment fn line_fragment(v: Line) -> @location(0) vec4<f32> {
    return vec4(seen(v.color.rgb), v.color.a);
}
