//! Числа как в JavaScript: случайные числа, хэши, шум Перлина, округления.
//! Один и тот же seed даёт один и тот же мир у всех, поэтому здесь ничего нельзя «улучшать».

/// Генератор случайных чисел mulberry32 → числа в [0, 1)
#[derive(Clone, Debug)]
pub struct Mulberry32(u32);

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// Из числа вида hash2(…) · 2³²
    pub fn from_hash(hash: f64) -> Self {
        Self((hash * 4294967296.0) as i64 as u32)
    }

    /// Следующее число от 0 до 1. Имя — как в прежней игре, с перебором последовательностей не связано
    #[allow(clippy::should_implement_trait)]
    #[inline]
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }

    /// Целое от 0 до n − 1
    #[inline]
    pub fn below(&mut self, n: i32) -> i32 {
        (self.next() * f64::from(n)).floor() as i32
    }

    /// Целое от a до b включительно
    #[inline]
    pub fn range(&mut self, (a, b): (i32, i32)) -> i32 {
        a + (self.next() * f64::from(b - a + 1)).floor() as i32
    }
}

/// Хэш целых координат → число в [0, 1)
#[inline]
pub fn hash2(x: i32, z: i32, seed: i32) -> f64 {
    let mut h = (x.wrapping_mul(374_761_393))
        .wrapping_add(z.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(982_451_653)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h = (h ^ (h >> 16)).wrapping_mul(2_246_822_519);
    f64::from(h ^ (h >> 13)) / 4294967296.0
}

/// Math.round: половина — всегда вверх
#[inline]
pub fn round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// Math.hypot движка V8: деление на наибольшее и сложение с поправкой (Кэхэн)
pub fn hypot(v: &[f64]) -> f64 {
    let max = v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut fix) = (0.0_f64, 0.0_f64);
    for x in v {
        let n = x / max;
        let add = n * n - fix;
        let next = sum + add;
        fix = (next - sum) - add;
        sum = next;
    }
    sum.sqrt() * max
}

/// Синус и косинус из libm, а не из Windows: на разных компьютерах последний знак обязан совпасть
#[inline]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
#[inline]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

#[inline]
pub fn clamp(v: f64, a: f64, b: f64) -> f64 {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}

#[inline]
pub fn smoothstep(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp((v - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Math.floor до целого
#[inline]
pub fn floor(x: f64) -> i32 {
    x.floor() as i32
}

/// Math.sign: у нуля знака нет
#[inline]
pub fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

#[inline]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
#[inline]
pub fn hypot2(x: f64, z: f64) -> f64 {
    hypot(&[x, z])
}

/// Округлить до сотых — так числа уходят в сеть и в сохранение
#[inline]
pub fn cents(v: f64) -> f64 {
    round(v * 100.0) / 100.0
}

/// Точка или вектор
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn axis(&self, i: usize) -> f64 {
        [self.x, self.y, self.z][i]
    }

    #[inline]
    pub fn axis_mut(&mut self, i: usize) -> &mut f64 {
        match i {
            0 => &mut self.x,
            1 => &mut self.y,
            _ => &mut self.z,
        }
    }

    pub fn distance(self, o: Self) -> f64 {
        hypot(&[self.x - o.x, self.y - o.y, self.z - o.z])
    }

    /// Расстояние по земле
    pub fn flat(self, o: Self) -> f64 {
        hypot2(self.x - o.x, self.z - o.z)
    }
}

/// Перестановка 0…255, удвоенная, чтобы не делать & 255 при каждом обращении
fn build_perm(rand: &mut Mulberry32) -> [u8; 512] {
    let mut p = [0u8; 256];
    for (i, v) in p.iter_mut().enumerate() {
        *v = i as u8;
    }
    for i in (1..256).rev() {
        let j = rand.below(i as i32 + 1) as usize;
        p.swap(i, j);
    }
    std::array::from_fn(|i| p[i & 255])
}

#[inline(always)]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
#[inline(always)]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

/// Шум Перлина (улучшенный, 2002 г.) в плоскости: рельеф, биомы. Результат примерно в [−1, 1]
#[derive(Clone)]
pub struct Perlin2(Box<[u8; 512]>);

impl Perlin2 {
    pub fn new(rand: &mut Mulberry32) -> Self {
        Self(Box::new(build_perm(rand)))
    }

    #[inline]
    pub fn at(&self, x: f64, y: f64) -> f64 {
        #[inline(always)]
        fn g(h: u8, x: f64, y: f64) -> f64 {
            const G: [[f64; 2]; 8] = [[1., 1.], [-1., 1.], [1., -1.], [-1., -1.], [1., 0.], [-1., 0.], [0., 1.], [0., -1.]];
            let v = G[(h & 7) as usize];
            v[0] * x + v[1] * y
        }
        let p = &*self.0;
        let (fx, fy) = (x.floor(), y.floor());
        let (xi, yi) = ((fx as i64 & 255) as usize, (fy as i64 & 255) as usize);
        let (x, y) = (x - fx, y - fy);
        let (u, v) = (fade(x), fade(y));
        let (a, b) = (p[xi] as usize + yi, p[xi + 1] as usize + yi);
        lerp(v, lerp(u, g(p[a], x, y), g(p[b], x - 1.0, y)), lerp(u, g(p[a + 1], x, y - 1.0), g(p[b + 1], x - 1.0, y - 1.0)))
    }

    /// Фрактальный шум: сумма октав, примерно [−1, 1]
    #[inline]
    pub fn fbm(&self, x: f64, z: f64, octaves: u32) -> f64 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for _ in 0..octaves {
            sum += self.at(x * freq, z * freq) * amp;
            norm += amp;
            amp *= 0.5;
            freq *= 2.0;
        }
        sum / norm
    }
}

/// Шум Перлина в объёме: пещеры и залежи
#[derive(Clone)]
pub struct Perlin3(Box<[u8; 512]>);

#[inline(always)]
fn grad3(h: u8, x: f64, y: f64, z: f64) -> f64 {
    let h = h & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 != 0 { -u } else { u }) + (if h & 2 != 0 { -v } else { v })
}

impl Perlin3 {
    pub fn new(rand: &mut Mulberry32) -> Self {
        Self(Box::new(build_perm(rand)))
    }

    #[inline]
    pub fn at(&self, x: f64, y: f64, z: f64) -> f64 {
        let p = &*self.0;
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let (xi, yi, zi) = ((fx as i64 & 255) as usize, (fy as i64 & 255) as usize, (fz as i64 & 255) as usize);
        let (x, y, z) = (x - fx, y - fy, z - fz);
        let (u, v, w) = (fade(x), fade(y), fade(z));
        let a = p[xi] as usize + yi;
        let (aa, ab) = (p[a] as usize + zi, p[a + 1] as usize + zi);
        let b = p[xi + 1] as usize + yi;
        let (ba, bb) = (p[b] as usize + zi, p[b + 1] as usize + zi);
        lerp(
            w,
            lerp(
                v,
                lerp(u, grad3(p[aa], x, y, z), grad3(p[ba], x - 1.0, y, z)),
                lerp(u, grad3(p[ab], x, y - 1.0, z), grad3(p[bb], x - 1.0, y - 1.0, z)),
            ),
            lerp(
                v,
                lerp(u, grad3(p[aa + 1], x, y, z - 1.0), grad3(p[ba + 1], x - 1.0, y, z - 1.0)),
                lerp(u, grad3(p[ab + 1], x, y - 1.0, z - 1.0), grad3(p[bb + 1], x - 1.0, y - 1.0, z - 1.0)),
            ),
        )
    }
}

/// Шум вдоль вертикали: `x` и `z` постоянны, меняется только `y`. Между узлами решётки он складывается всего из
/// двух прямых, поэтому считается в несколько раз быстрее `at`. Последние знаки при этом другие, так что годится он
/// только для сравнений: ближе `Line::BLUR` к порогу нужно точное значение — `exact`.
pub struct Line<'a> {
    noise: &'a Perlin3,
    x: f64,
    z: f64,
    /// Номера углов решётки: по X — два, по Z — один
    ends: [usize; 2],
    zi: usize,
    /// Место внутри клетки решётки и вес каждого из четырёх рёбер
    side: [[f64; 2]; 4],
    weight: [f64; 4],
    cell: f64,
    /// Наклон и начало прямых от нижнего и верхнего узлов
    lines: [[f64; 2]; 2],
    /// Больше этого в клетке не бывает
    most: f64,
}

/// Направления `grad3` множителями при x, y, z
static SLOPES: [[f64; 3]; 16] = {
    let mut t = [[0.0; 3]; 16];
    let mut h = 0;
    while h < 16 {
        let u = if h < 8 { 0 } else { 1 };
        let v = if h < 4 {
            1
        } else if h == 12 || h == 14 {
            0
        } else {
            2
        };
        t[h][u] += if h & 1 != 0 { -1.0 } else { 1.0 };
        t[h][v] += if h & 2 != 0 { -1.0 } else { 1.0 };
        h += 1;
    }
    t
};

impl<'a> Line<'a> {
    /// Запас на расхождение с точным расчётом: на деле оно около 10⁻¹⁵
    pub const BLUR: f64 = 1e-10;

    pub fn new(noise: &'a Perlin3, x: f64, z: f64) -> Self {
        let (fx, fz) = (x.floor(), z.floor());
        let xi = (fx as i64 & 255) as usize;
        let (dx, dz) = (x - fx, z - fz);
        let (u, w) = (fade(dx), fade(dz));
        Self {
            noise,
            x,
            z,
            ends: [noise.0[xi] as usize, noise.0[xi + 1] as usize],
            zi: (fz as i64 & 255) as usize,
            side: [[dx, dz], [dx - 1.0, dz], [dx, dz - 1.0], [dx - 1.0, dz - 1.0]],
            weight: [(1.0 - u) * (1.0 - w), u * (1.0 - w), (1.0 - u) * w, u * w],
            cell: f64::NAN,
            lines: [[0.0; 2]; 2],
            most: 0.0,
        }
    }

    fn enter(&mut self, cell: f64) {
        let p = &*self.noise.0;
        let yi = (cell as i64 & 255) as usize;
        self.cell = cell;
        for (up, line) in self.lines.iter_mut().enumerate() {
            let knot = self.ends.map(|a| p[a + yi + up] as usize + self.zi);
            let (mut slope, mut start) = (0.0, 0.0);
            for (k, (w, [dx, dz])) in self.weight.iter().zip(self.side).enumerate() {
                let g = &SLOPES[(p[knot[k & 1] + (k >> 1)] & 15) as usize];
                slope += w * g[1];
                start += w * (g[0] * dx + g[2] * dz);
            }
            *line = [slope, start - slope * up as f64];
        }
        self.most = self.lines.iter().fold(f64::MIN, |m, l| m.max(l[1]).max(l[1] + l[0]));
    }

    /// Почти точное значение
    #[inline]
    pub fn near(&mut self, y: f64) -> f64 {
        let cell = y.floor();
        if cell != self.cell {
            self.enter(cell);
        }
        let t = y - cell;
        let [low, high] = self.lines.map(|[slope, start]| slope * t + start);
        low + fade(t) * (high - low)
    }

    /// То же значение, что у `Perlin3::at`
    pub fn exact(&self, y: f64) -> f64 {
        self.noise.at(self.x, y, self.z)
    }

    /// `at(…) > limit`, без ошибок
    #[inline]
    pub fn over(&mut self, y: f64, limit: f64) -> bool {
        let cell = y.floor();
        if cell != self.cell {
            self.enter(cell);
        }
        if self.most < limit - Self::BLUR {
            return false;
        }
        let v = self.near(y);
        if (v - limit).abs() > Self::BLUR { v > limit } else { self.exact(y) > limit }
    }
}

/// Симплекс-шум в плоскости, результат примерно в [−1, 1]
#[derive(Clone)]
pub struct Simplex2 {
    perm: Box<[u8; 512]>,
}

impl Simplex2 {
    pub fn new(rand: &mut Mulberry32) -> Self {
        Self { perm: Box::new(build_perm(rand)) }
    }

    pub fn at(&self, xin: f64, yin: f64) -> f64 {
        const GRAD: [[f64; 2]; 12] = [
            [1., 1.],
            [-1., 1.],
            [1., -1.],
            [-1., -1.],
            [1., 0.],
            [-1., 0.],
            [1., 0.],
            [-1., 0.],
            [0., 1.],
            [0., -1.],
            [0., 1.],
            [0., -1.],
        ];
        let (f2, g2) = (0.5 * (3f64.sqrt() - 1.0), (3.0 - 3f64.sqrt()) / 6.0);
        let s = (xin + yin) * f2;
        let (i, j) = ((xin + s).floor(), (yin + s).floor());
        let t = (i + j) * g2;
        let (x0, y0) = (xin - (i - t), yin - (j - t));
        let i1 = usize::from(x0 > y0);
        let j1 = 1 - i1;
        let (x1, y1) = (x0 - i1 as f64 + g2, y0 - j1 as f64 + g2);
        let (x2, y2) = (x0 - 1.0 + 2.0 * g2, y0 - 1.0 + 2.0 * g2);
        let (ii, jj) = ((i as i64 & 255) as usize, (j as i64 & 255) as usize);
        let p = &*self.perm;
        let corner = |x: f64, y: f64, k: usize| {
            let mut t = 0.5 - x * x - y * y;
            if t <= 0.0 {
                return 0.0;
            }
            let g = GRAD[(p[k] % 12) as usize];
            t *= t;
            t * t * (g[0] * x + g[1] * y)
        };
        let mut n = 0.0;
        n += corner(x0, y0, ii + p[jj] as usize);
        n += corner(x1, y1, ii + i1 + p[jj + j1] as usize);
        n += corner(x2, y2, ii + 1 + p[jj + 1] as usize);
        70.0 * n
    }
}
