// Интерфейс: прямоугольники со скруглением, рамкой, тенью, переливом и картинкой. Цвета — sRGB, как в браузере.

struct Screen {
    size: vec2<f32>,
    rest: vec2<f32>,
}
@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var pages: texture_2d_array<f32>;
@group(0) @binding(2) var smooth_dots: sampler;

const PAGE = 1024.0;
const SHARP = 1u;
const INNER = 2u;
const MASK = 4u;
const HOLLOW = 8u;
const INK = 16u;
const DOTS = 32u;

struct Quad {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,                         // от середины, до поворота
    @location(1) @interpolate(flat) half: vec2<f32>,
    @location(2) @interpolate(flat) picture: vec4<f32>,
    @location(3) @interpolate(flat) seen: vec4<f32>,
    @location(4) @interpolate(flat) shape: vec4<f32>,
    @location(5) @interpolate(flat) look: vec2<u32>,
    @location(6) @interpolate(flat) from_color: vec4<f32>,
    @location(7) @interpolate(flat) to_color: vec4<f32>,
    @location(8) @interpolate(flat) edge: vec4<f32>,
    @location(9) @interpolate(flat) alpha: f32,
}

@vertex fn quad_vertex(
    @builtin(vertex_index) vertex: u32,
    @location(0) area: vec4<f32>, @location(1) picture: vec4<f32>, @location(2) seen: vec4<f32>, @location(3) shape: vec4<f32>,
    @location(4) turn: vec2<f32>, @location(5) look: vec2<u32>,
    @location(6) from_color: vec4<f32>, @location(7) to_color: vec4<f32>, @location(8) edge: vec4<f32>,
) -> Quad {
    let half = area.zw * 0.5;
    // Размытый край выступает наружу, повёрнутому нужен запас на сглаживание
    let more = select(shape.z, 0.0, (look.y & INNER) != 0u) + select(0.0, 1.0, turn.x != 0.0 || fract(area.x) + fract(area.y) != 0.0);
    let corner = vec2(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
    let at = corner * (half + more);
    let c = cos(turn.x);
    let s = sin(turn.x);
    let p = area.xy + half + vec2(at.x * c - at.y * s, at.x * s + at.y * c);
    let clip = vec4(p.x / screen.size.x * 2.0 - 1.0, 1.0 - p.y / screen.size.y * 2.0, 0.0, 1.0);
    return Quad(clip, at, half, picture, seen, shape, look, from_color, to_color, edge, turn.y);
}

/// Расстояние до края: внутри отрицательное
fn outside(p: vec2<f32>, half: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half + radius;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn over(top: vec4<f32>, under: vec4<f32>) -> vec4<f32> {
    return top + under * (1.0 - top.a);
}

/// Плотность края буквы, как её считает Chromium: будто светлое и тёмное складываются по-честному, а не в sRGB
fn ink(cover: f32, color: vec3<f32>) -> f32 {
    let power = screen.rest.x;
    let lum = pow(dot(pow(color, vec3(power)), vec3(0.2126, 0.7152, 0.0722)), 1.0 / power);
    let back = 1.0 - lum;
    let a = cover + (1.0 - cover) * cover * screen.rest.y * pow(back, power);
    if abs(back - lum) < 0.01 { return a; }
    let out = pow(max(pow(lum, power) * a + pow(back, power) * (1.0 - a), 0.0), 1.0 / power);
    return clamp((out - back) / (lum - back), 0.0, 1.0);
}

fn shade(v: Quad) -> vec4<f32> {
    let p = v.clip.xy;
    if p.x < v.seen.x || p.y < v.seen.y || p.x > v.seen.z || p.y > v.seen.w { discard; }
    let radius = min(v.shape.x, min(v.half.x, v.half.y));
    let d = outside(v.at, v.half, radius);
    let flags = v.look.y;
    var cover = clamp(0.5 - d, 0.0, 1.0);
    if v.shape.z > 0.0 {
        if (flags & INNER) != 0u {
            let k = clamp(1.0 + d / v.shape.z, 0.0, 1.0);
            cover *= k * k * (3.0 - 2.0 * k);
        } else {
            cover = 1.0 - smoothstep(-v.shape.z, v.shape.z, d);
        }
    }
    // Перелив, как в CSS: крайние цвета приходятся на углы
    let way = vec2(sin(v.shape.w), -cos(v.shape.w));
    let long = max(dot(abs(way), v.half) * 2.0, 1e-3);
    let k = clamp(dot(v.at, way) / long + 0.5, 0.0, 1.0);
    let a = vec4(v.from_color.rgb * v.from_color.a, v.from_color.a);
    let b = vec4(v.to_color.rgb * v.to_color.a, v.to_color.a);
    var c = mix(a, b, k);
    if v.look.x > 0u {
        var uv = v.picture.xy + (v.at / v.half * 0.5 + 0.5) * v.picture.zw;
        if (flags & SHARP) != 0u { uv = floor(uv) + 0.5; }
        if (flags & DOTS) != 0u {
            let one = max(v.half.x * 2.0 / v.picture.z, 1.0); // точек экрана в точке картинки
            let t = uv - 0.5;
            uv = floor(t) + 0.5 + clamp((fract(t) - 0.5) * one + 0.5, vec2(0.0), vec2(1.0));
        }
        uv = clamp(uv, v.picture.xy + 0.5, v.picture.xy + v.picture.zw - 0.5);
        let t = textureSampleLevel(pages, smooth_dots, uv / PAGE, i32(v.look.x) - 1, 0.0);
        if (flags & MASK) != 0u {
            c *= select(t.a, ink(t.a, v.from_color.rgb), (flags & INK) != 0u);
        } else {
            c = over(vec4(t.rgb * t.a, t.a), c);
        }
    }
    if v.shape.y > 0.0 {
        let border = clamp(d + v.shape.y + 0.5, 0.0, 1.0);
        let edge = vec4(v.edge.rgb * v.edge.a, v.edge.a);
        c = mix(select(c, vec4(0.0), (flags & HOLLOW) != 0u), over(edge, select(c, vec4(0.0), (flags & HOLLOW) != 0u)), border);
    }
    return c * cover * v.alpha;
}

@fragment fn quad_fragment(v: Quad) -> @location(0) vec4<f32> {
    return shade(v);
}
