// Звери со скелетом. Вершину ведут матрицы костей — те же, что на процессоре (`cow::skinned`); сетка, картинка и углы
// у всех зверей одного вида общие.

struct Bone {
    x: vec4<f32>,
    y: vec4<f32>,
    z: vec4<f32>,
}

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var dots: sampler;
@group(2) @binding(0) var<storage, read> bones: array<Bone>;

struct Puppet {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) normal: vec3<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) air: f32,
}

@vertex fn puppet_vertex(
    @location(0) p: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>,
    @location(3) joints: vec4<u32>, @location(4) weights: vec4<f32>,
    @location(5) color: vec4<f32>, @location(6) air: f32, @location(7) first: u32,
) -> Puppet {
    var x = vec4(0.0);
    var y = vec4(0.0);
    var z = vec4(0.0);
    for (var i = 0u; i < 4u; i++) {
        if weights[i] > 0.0 {
            let b = bones[first + joints[i]];
            x += b.x * weights[i];
            y += b.y * weights[i];
            z += b.z * weights[i];
        }
    }
    let q = vec4(p, 1.0);
    let at = vec3(dot(x, q), dot(y, q), dot(z, q));
    // Кость бывает сплющена: нормаль ведёт обратная транспонированная матрица, длина ей не нужна
    let n = mat3x3(cross(y.xyz, z.xyz), cross(z.xyz, x.xyz), cross(x.xyz, y.xyz));
    let turned = vec3(dot(n[0], normal), dot(n[1], normal), dot(n[2], normal));
    return Puppet(frame.view_proj * vec4(at, 1.0), at, uv, turned, color, air);
}

/// Грани затенены по сторонам света, как у остальных зверей и блоков: верх светлее всего, низ — темнее
fn side_shade(normal: vec3<f32>) -> f32 {
    let n = normal / max(length(normal), 1e-12);
    let k = n * n;
    return k.x * 0.8 + k.z * 0.9 + k.y * select(0.62, 1.0, n.y > 0.0);
}

/// Прозрачность картинки не читается: материал непрозрачный. Изнанка видна и освещена со своей стороны
fn coat(v: Puppet, front: bool, shaded: f32) -> vec3<f32> {
    let t = textureSampleLevel(picture, dots, v.uv, 0.0);
    return t.rgb * v.color.rgb * mix(1.0, side_shade(select(-v.normal, v.normal, front)), shaded);
}

@fragment fn puppet_fragment(v: Puppet, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let dist = length(v.at);
    let air = fog(v.at, dist);
    return vec4(mix(seen(aerial(coat(v, front, 1.0), dist, v.air)), seen(air.rgb), air.a * v.color.a), 1.0);
}

/// Крупный план — сразу на экран. Тумана в нём нет, и на его месте — сколько затенять грани: 0 — чистые цвета картинки
@fragment fn puppet_close(v: Puppet, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return vec4(encoded(clamp(coat(v, front, v.color.a), vec3(0.0), vec3(1.0))), 1.0);
}
