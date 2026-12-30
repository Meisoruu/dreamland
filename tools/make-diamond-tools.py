"""Алмазные инструменты и стеклянная бутылка.

blender -b --factory-startup -P tools/make-diamond-tools.py (из корня проекта)

Инструменты — по концептам автора от 30.12.2026. Основа — каменные модели (reference/game/models): рукоять, кожаная
обмотка с хвостиком и верёвка с узлом остаются на своих местах, поэтому хват и движения те же. Каменная головка
заменяется новой алмазной (у мотыги форма прежняя — так решил автор), раскраска вся новая: без сколов, трещин и потёртостей.
Пишет crates/art/data/diamond_*.bin и .png, bottle_* и art/diamond-tools.blend.
Оси игры (x, y, z) → Blender (x, −z, y).
"""
import json
import struct
from math import cos, hypot, pi, sin
from pathlib import Path

import bmesh
import bpy
import numpy as np

root = Path(__file__).resolve().parents[1]
stone = root / 'reference/game/models'
data = root / 'crates/art/data'
SIZE = 128
DENSITY = 166  # точек текстуры на блок, как у каменных
rng = np.random.default_rng(7)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.view_settings.view_transform = 'Standard'

# ---------- текстура: место [u, v, ширина, высота] в точках, сверху вниз; кожа, дерево и верёвка — как у каменных
LEATHER, WOOD, ROPE = (0, 0, 70, 39), (70, 0, 27, 128), (97, 0, 31, 128)
LIGHT, DARK, FACE = (0, 39, 70, 12), (0, 51, 70, 12), (0, 63, 70, 65)
# У меча клинок во всю высоту слева: светлая и тёмная половины, рядом столбец кромки
BLADE, EDGE, GEM = (0, 0, 32, 128), (32, 0, 18, 128), (50, 39, 20, 89)
TEAL = [0x01606c, 0x03747d, 0x058a8f, 0x07a19f, 0x10b8ae, 0x2bcdbd, 0x55e0cd, 0x8cf0dd, 0xbdfaea]


def rgb(c):
    return np.array([c >> 16, c >> 8 & 255, c & 255], 'f') / 255


def mosaic(w, h, wide, high):
    """Ровная мозаика 0…1: неодинаковые плашки, сдвинутые от ряда к ряду."""
    out = np.zeros((h, w))
    y = 0
    while y < h:
        tall = int(rng.integers(1, high + 1))
        x = -int(rng.integers(0, wide))
        while x < w:
            long = int(rng.integers(max(1, wide // 2), wide + 1))
            out[y:y + tall, max(x, 0):x + long] = rng.random()
            x += long
        y += tall
    return out


def paint(px, rect, tones, tone, wide, high, spread):
    """tone(x, y) — номер цвета до мозаики."""
    u, v, w, h = rect
    noise = 0.65 * mosaic(w, h, wide, high) + 0.35 * mosaic(w, h, wide * 2, high * 2)
    for y in range(h):
        for x in range(w):
            k = tone(x, y) + (noise[y, x] - 0.5) * spread
            px[v + y, u + x, :3] = rgb(tones[int(np.clip(round(k), 0, len(tones) - 1))])


def sheet(face=None, sword=False, rings=False):
    px = np.ones((SIZE, SIZE, 4), 'f')
    red = [0x74291f, 0x8a3329, 0x9c3d32, 0xae4a3c, 0xc05a49]
    brown = [0x55301d, 0x693d25, 0x7c4a2d, 0x8f5936, 0xa26a42, 0xb47c50]
    paint(px, (50, 0, 20, 39) if sword else LEATHER, red, lambda x, y: 2, 4, 2, 4.4)
    paint(px, WOOD, brown, lambda x, y: 2.5 + 0.7 * sin(x * 0.9), 2, 9, 4.4)
    paint(px, ROPE, [0xa97a41, 0xc69658, 0xdcb273, 0xecca90, 0xf6dfae], lambda x, y: [0.6, 2, 3, 3.4, 2.4, 1.4][(x + 2 * y) // 2 % 6], 2, 1, 1.6)
    if rings:  # торец рукояти: годовые кольца
        for y in range(3, 14):
            for x in range(78, 90):
                px[y, x, :3] = rgb(brown[3 + int(max(abs(x - 83.5), abs(y - 8.5))) // 2 % 2 * 2 - 1])
    if sword:
        stripe = lambda x, y: 0.9 * sin((y * 1.0 + x * 0.7) / 5.5)  # косые отблески вдоль клинка
        paint(px, BLADE, TEAL, lambda x, y: (5.1 if x < 16 else 1.9) + stripe(x, y) + (1.5 if x == 15 else 0), 4, 3, 2.4)
        paint(px, EDGE, TEAL, lambda x, y: 7.1, 4, 4, 2.2)
        paint(px, GEM, TEAL, lambda x, y: 4 if y < 60 else 6.6, 4, 3, 2.4)
    else:
        paint(px, LIGHT, TEAL, lambda x, y: 7.1, 4, 4, 2.2)
        paint(px, DARK, TEAL, lambda x, y: 1.5, 4, 3, 2.0)
        paint(px, FACE, TEAL, face, 4, 3, 2.6)
    return px


def picture(name, px):
    h, w = px.shape[:2]
    image = bpy.data.images.new(name, w, h, alpha=True)
    image.alpha_mode = 'CHANNEL_PACKED'
    image.pixels.foreach_set(px[::-1].astype('f').ravel())
    image.filepath_raw = str(data / (name + '.png'))
    image.file_format = 'PNG'
    image.save()
    image.pack()
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    tex = m.node_tree.nodes.new('ShaderNodeTexImage')
    tex.image, tex.interpolation = image, 'Closest'
    surface = m.node_tree.nodes['Principled BSDF']
    surface.inputs['Roughness'].default_value = 0.35
    m.node_tree.links.new(tex.outputs[0], surface.inputs['Base Color'])
    m.node_tree.links.new(tex.outputs[1], surface.inputs['Alpha'])
    return m


# ---------- построение
class Model:
    def __init__(self, name, material, size=SIZE):
        self.name, self.material, self.size, self.parts = name, material, size, []
        self.place = None  # куда переставить деталь после раскраски
        self.box = bpy.data.collections.new(name)
        scene.collection.children.link(self.box)

    def add(self, name, points, faces, uv, closed=True):
        """points — в осях игры; uv(face, corners, normal) → точки текстуры."""
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata([(x, -z, y) for x, y, z in points], [], faces)
        if closed:
            bm = bmesh.new()
            bm.from_mesh(mesh)
            bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
            bm.to_mesh(mesh)
            bm.free()
        layer = mesh.uv_layers.new(name='UV')
        for poly in mesh.polygons:
            corners = [mesh.vertices[mesh.loops[k].vertex_index].co for k in poly.loop_indices]
            corners = [(c.x, c.z, -c.y) for c in corners]
            n = poly.normal
            for k, (u, v) in zip(poly.loop_indices, uv(poly.index, corners, (n.x, n.z, -n.y))):
                layer.data[k].uv = (u / self.size, 1 - v / self.size)
        if self.place:
            for v in mesh.vertices:
                x, y, z = self.place(v.co.x, v.co.z, -v.co.y)
                v.co = (x, -z, y)
            mesh.update()
        mesh.materials.append(self.material)
        self.box.objects.link(bpy.data.objects.new(name, mesh))
        self.parts.append(mesh)

    def loft(self, name, rings, uv, caps=True):
        """Сечения с одинаковым числом точек подряд; сечение из одной точки — остриё."""
        points, at = [], []
        for r in rings:
            at.append(list(range(len(points), len(points) + len(r))))
            points += r
        faces = []
        for a, b in zip(at, at[1:]):
            n = max(len(a), len(b))
            for i in range(n):
                j = (i + 1) % n
                if len(a) == 1:
                    faces.append((a[0], b[j], b[i]))
                elif len(b) == 1:
                    faces.append((a[i], a[j], b[0]))
                else:
                    faces.append((a[i], a[j], b[j], b[i]))
        if caps:
            faces += [r for r in (at[0], at[-1][::-1]) if len(r) > 2]
        self.add(name, points, faces, uv)

    def write(self):
        pos, normal, uv = [], [], []
        for mesh in self.parts:
            mesh.calc_loop_triangles()
            layer = mesh.uv_layers['UV'].data
            for t in mesh.loop_triangles:
                if t.area < 1e-9:
                    continue
                for v, loop in zip(t.vertices, t.loops):
                    x, y, z = mesh.vertices[v].co
                    pos += [x, z, -y]
                    normal += [t.normal.x, t.normal.z, -t.normal.y]
                    uv += [layer[loop].uv.x, 1 - layer[loop].uv.y]
        n = len(pos) // 3
        assert n < 65536
        out = struct.pack('<II', n, n) + b''.join(np.array(a, '<f4').tobytes() for a in (pos, normal, uv))
        (data / (self.name + '.bin')).write_bytes(out + np.arange(n, dtype='<u2').tobytes())
        print(self.name, 'треугольников', n // 3)


def ring(centre, along, wide, high, sides=8, turn=0.5):
    """Сечение поперёк направления `along` в плоскости xy."""
    d = hypot(*along)
    ax, ay = along[0] / d, along[1] / d
    out = []
    for k in range(sides):
        a = 2 * pi * (k + turn) / sides
        s, z = wide * cos(a) / cos(pi / sides), high * sin(a) / cos(pi / sides)
        out.append((centre[0] + ay * s, centre[1] - ax * s, z))
    return out


# ---------- части каменных моделей
def shells(tool):
    a = json.loads((stone / (tool + '.json')).read_text())['data']
    pos, tex, index = a['attributes']['position']['array'], a['attributes']['uv']['array'], a['index']['array']
    same, vertex = {}, []
    for i in range(0, len(pos), 3):
        vertex.append(same.setdefault(tuple(round(v, 5) for v in pos[i:i + 3]), len(same)))
    boss = list(range(len(same)))

    def find(v):
        while boss[v] != v:
            boss[v] = v = boss[boss[v]]
        return v

    tris = [index[i:i + 3] for i in range(0, len(index), 3)]
    for t in tris:
        for v in t[1:]:
            boss[find(vertex[v])] = find(vertex[t[0]])
    out = {}
    for t in tris:
        out.setdefault(find(vertex[t[0]]), []).append(t)
    for ts in out.values():
        yield [tuple(pos[v * 3:v * 3 + 3]) for t in ts for v in t], [(tex[v * 2] * SIZE, tex[v * 2 + 1] * SIZE) for t in ts for v in t]


def base(m, tool, skip=lambda us: False, moved=lambda points: None, whole=False):
    """Всё, кроме камня (whole — вместе с ним): дерево, кожа, верёвка — на своих местах и со своей развёрткой."""
    kept = 0
    for points, own in shells(tool):
        us, vs = [u for u, v in own], [v for u, v in own]
        rock = max(us) < 70 and max(vs) > 38.5
        if (rock and not whole) or skip(us):
            continue
        kept += 1
        m.place = moved(points)
        name = 'Алмаз' if rock else 'Верёвка' if min(us) > 97 else 'Дерево' if min(us) > 69.5 else 'Кожа'
        m.add(name, points, [(i, i + 1, i + 2) for i in range(0, len(points), 3)], lambda f, c, n, own=own: own[f * 3:f * 3 + 3], False)
    m.place = None
    assert kept > 8, 'каменная модель не узнана: ' + tool


def snug(k):
    """Верёвка крест-накрест ложится на тонкую головку плотнее; хвостик кожи сдвинут с расширенного низа."""
    def moved(points):
        if min(p[1] for p in points) > 0.35 and max(p[2] for p in points) > 0.045 and min(p[2] for p in points) < -0.045:
            return lambda x, y, z: (x, y, z * k)
        if max(p[1] for p in points) < -0.08 and min(p[2] for p in points) > 0:
            return lambda x, y, z: (x + 0.012, y, z + 0.004)
    return moved


def butt(m, tool):
    """Расширенный низ рукояти."""
    low = [p for points, uv in shells(tool) for p in points if p[1] < -0.15 and min(u for u, v in uv) > 69.5]
    x = (min(p[0] for p in low) + max(p[0] for p in low)) / 2
    turned(m, 'Дерево', [ring((x, y), (0, 1), w, w * 0.92) for y, w in [(-0.168, 0.034), (-0.156, 0.043), (-0.1, 0.029)]], WOOD, WOOD)


# ---------- грани алмаза
def strip(rect, shift=0):
    """Полоса: первая сторона грани — вдоль u (у столбца — вдоль v), мозаика в натуральную величину."""
    def make(points):
        a, b, c = (np.array(p) for p in points[:3])
        e1 = (b - a) / max(np.linalg.norm(b - a), 1e-9)
        e2 = (c - a) - e1 * np.dot(c - a, e1)
        e2 /= max(np.linalg.norm(e2), 1e-9)
        u0, v0, w, h = rect
        tall = h > w and rect != WOOD  # волокна дерева — вдоль рукояти

        def uv(corners):
            flat_ = [((np.array(p) - a) @ e1 * DENSITY, (np.array(p) - a) @ e2 * DENSITY) for p in corners]
            s, t = [p[0] for p in flat_], [p[1] for p in flat_]
            if tall:
                s, t = t, s
            out = []
            for list_, size, off in ((s, w, 0 if tall else shift), (t, h, shift if tall else 0)):
                lo, span = min(list_), max(list_) - min(list_)
                k = min(1, (size - 0.2) / max(span, 1e-6))
                from_ = 0.1 + off % max(size - 0.2 - span * k, 1e-6)
                out.append([from_ + (v - lo) * k for v in list_])
            return [(u0 + x, v0 + y) for x, y in zip(*out)]
        return uv
    return make


def plan(rect, u, v):
    """Лицевая сторона: точка модели → место рисунка."""
    def make(points):
        u0, v0, w, h = rect
        return lambda corners: [(u0 + min(max(u(*p), 0.1), w - 0.1), v0 + min(max(v(*p), 0.1), h - 0.1)) for p in corners]
    return make


def solid(m, name, points, faces):
    """faces: (номера точек, краска)."""
    maps = [ink([points[i] for i in f]) for f, ink in faces]
    m.add(name, points, [f for f, _ in faces], lambda k, corners, n: maps[k](corners))


def chain(m, name, rings, ink, caps=(None, None)):
    """Сечения подряд; ink(номер пролёта, номер стороны) — краска. Сечение из одной точки — остриё."""
    points, at, faces = [], [], []
    for r in rings:
        at.append(list(range(len(points), len(points) + len(r))))
        points += r
    for s, (a, b) in enumerate(zip(at, at[1:])):
        n = max(len(a), len(b))
        for i in range(n):
            j = (i + 1) % n
            if len(a) == 1:
                faces.append(((b[i], b[j], a[0]), ink(s, i)))
            elif len(b) == 1:
                faces.append(((a[i], a[j], b[0]), ink(s, i)))
            else:
                p = [points[k] for k in (a[i], a[j], b[j], b[i])]
                n1 = np.cross(np.subtract(p[1], p[0]), np.subtract(p[2], p[0]))
                off = abs(np.dot(n1, np.subtract(p[3], p[0]))) / max(np.linalg.norm(n1), 1e-9)
                if off < 1e-5:
                    faces.append(((a[i], a[j], b[j], b[i]), ink(s, i)))
                else:
                    faces += [((a[i], a[j], b[j]), ink(s, i)), ((b[j], b[i], a[i]), ink(s, i))]
    for r, cap in zip((at[0], at[-1]), caps):
        if cap and len(r) > 2:
            faces.append((tuple(r), cap))
    solid(m, name, points, faces)


def turned(m, name, rings, end=LIGHT, side=None):
    """Гранёная деталь: светлее сверху и слева."""
    def ink(s, i):
        mid = np.mean(rings[s] + rings[s + 1], axis=0)
        k = np.mean([rings[s][i % len(rings[s])], rings[s][(i + 1) % len(rings[s])]], axis=0) - mid
        k = k / max(np.linalg.norm(k), 1e-9)
        lit = k[1] * 0.8 - k[0] * 0.35 + k[2] * 0.25
        rect = side or (LIGHT if lit > 0.62 else DARK if lit < -0.3 else FACE)
        return strip(rect, 7 * i + 13 * s)
    chain(m, name, rings, ink, (strip(end), strip(end)))


def pickaxe():
    def face(x, y):  # x — расстояние от рукояти, к концам светлее
        return 2.5 + 2.6 * (x / 52) ** 2 + (1.0 if y < 14 else 0)
    m = Model('diamond_pickaxe', picture('diamond_pickaxe', sheet(face)))
    base(m, 'stone_pickaxe', moved=snug(0.8))
    butt(m, 'stone_pickaxe')
    line = [(-0.312, 0.284, 0, 0), (-0.281, 0.332, 0.016, 0.011), (-0.232, 0.381, 0.026, 0.02), (-0.163, 0.42, 0.036, 0.03), (-0.082, 0.442, 0.046, 0.042),
            (0.0, 0.447, 0.05, 0.048), (0.082, 0.443, 0.047, 0.043), (0.163, 0.426, 0.041, 0.035), (0.23, 0.392, 0.036, 0.031), (0.276, 0.347, 0.033, 0.029), (0.306, 0.302, 0.03, 0.026)]
    rings = []
    for i, (x, y, w, t) in enumerate(line):
        if w == 0:
            rings.append([(x, y, 0.0)])
            continue
        a, b = line[max(i - 1, 0)], line[min(i + 1, len(line) - 1)]
        d = hypot(b[0] - a[0], b[1] - a[1])
        nx, ny = -(b[1] - a[1]) / d, (b[0] - a[0]) / d
        at = lambda k, z: (x + nx * w * k, y + ny * w * k, t * z)
        rings.append([at(1, -0.5), at(1, 0.5), at(0.62, 1), at(-0.62, 1), at(-1, 0.5), at(-1, -0.5), at(-0.62, -1), at(0.62, -1)])
    front = plan(FACE, lambda x, y, z: abs(x) * DENSITY, lambda x, y, z: (0.505 - y) * DENSITY * 0.8 + 6)
    kinds = [strip(LIGHT), strip(LIGHT, 9), front, strip(DARK, 5), strip(DARK, 21), strip(DARK, 5), front, strip(LIGHT, 9)]
    chain(m, 'Головка', rings, lambda s, i: kinds[i], (None, strip(LIGHT)))
    return m


def axe():
    def face(x, y):  # от обуха (темнее) к лезвию
        return 5.0 - 3.6 * min(x / 34, 1) + 0.5 * sin(y / 6)
    m = Model('diamond_axe', picture('diamond_axe', sheet(face)))
    base(m, 'stone_axe', moved=snug(0.8))
    butt(m, 'stone_axe')
    rows, mid = [1, 0.86, 0.45, 0, -0.45, -0.86, -1], 0.44
    rings = []
    # место кончика, прогиб середины, половина высоты, толщина
    for x, bow, high, thick in [(-0.208, 0.062, 0.142, 0), (-0.189, 0.046, 0.121, 0.015), (-0.145, 0.016, 0.082, 0.028), (-0.1, 0.004, 0.06, 0.04), (-0.066, 0, 0.051, 0.048), (0.04, 0, 0.05, 0.048)]:
        at = [(x - bow * (1 - n * n), mid + n * high) for n in rows]
        deep = [0.45, 1, 1, 1, 1, 1, 0.45]
        if thick == 0:
            rings.append([p + (0.0,) for p in at])
        else:
            rings.append(([p + (thick * k,) for p, k in zip(at, deep)], [p + (-thick * k,) for p, k in zip(at, deep)]))
    front = plan(FACE, lambda x, y, z: (x + 0.25) * DENSITY, lambda x, y, z: (0.585 - y) * DENSITY)
    points, faces = list(rings[0]), []
    at = [(list(range(7)),) * 2]
    for near, far in rings[1:]:
        k = len(points)
        points += near + far
        at.append((list(range(k, k + 7)), list(range(k + 7, k + 14))))

    def quad(a, b, c, d, ink):
        faces.extend([((a, b, c), ink), ((c, d, a), ink)])
    for s in range(len(at) - 1):
        for side in (0, 1):
            a, b = at[s][side], at[s + 1][side]
            for i in range(6):
                ink = strip(LIGHT, 11 * i) if s == 0 or i == 0 else strip(DARK, 11 * s) if i == 5 else front
                quad(a[i], a[i + 1], b[i + 1], b[i], ink)
        for i, ink in ((0, strip(LIGHT, 17 * s)), (6, strip(DARK, 17 * s))):
            (a, b), (c, d) = at[s], at[s + 1]
            if s == 0:
                faces.append(((a[i], c[i], d[i]), ink))
            else:
                quad(a[i], c[i], d[i], b[i], ink)
    near, far = at[-1]
    faces.append((tuple(near + far[::-1]), strip(DARK)))
    solid(m, 'Лезвие', points, faces)
    turned(m, 'Обух', [ring((x, mid), (1, 0), h, t) for x, h, t in [(0.03, 0.04, 0.036), (0.046, 0.055, 0.052), (0.082, 0.055, 0.052), (0.098, 0.04, 0.037)]])
    return m


def shovel():
    def face(x, y):  # дно ковша: к середине и вниз светлее, у стенок темнее
        return 5.2 - 0.17 * abs(x - 25) - 0.055 * max(0, 36 - y)
    m = Model('diamond_shovel', picture('diamond_shovel', sheet(face)))
    base(m, 'stone_shovel', moved=snug(0.86))
    butt(m, 'stone_shovel')
    half = [(0, 0.945), (0.062, 0.9), (0.115, 0.838), (0.127, 0.75), (0.136, 0.655), (0.05, 0.628)]
    inner = [(0, 0.914), (0.05, 0.877), (0.093, 0.824), (0.103, 0.745), (0.11, 0.681), (0.038, 0.658)]
    floor = [(0, 0.872), (0.034, 0.85), (0.066, 0.808), (0.076, 0.745), (0.08, 0.704), (0.029, 0.688)]
    around = lambda list_, z: [(x, y, z) for x, y in list_] + [(-x, y, z) for x, y in list_[:0:-1]]
    loops = [around(floor, -0.012), around(inner, 0.016), around(inner, 0.026), around(half, 0.026), around(half, -0.014), around(inner, -0.027)]
    for loop, z in ((3, 0.012), (4, 0.004)):  # остриё сходится
        loops[loop][0] = (0, 0.945, z)
    bowl = plan(FACE, lambda x, y, z: x * DENSITY + 25, lambda x, y, z: (0.945 - y) * DENSITY)
    inks = [bowl, strip(DARK, 5), strip(LIGHT, 3), None, strip(LIGHT, 11)]
    n = len(loops[0])

    def ink(s, i):
        if s == 3:  # бок: снизу темнее
            return strip(DARK if i in (4, 5, 6) else FACE, 9 * i)
        return inks[s]
    points, faces = [p for r in loops for p in r], []
    for s in range(len(loops) - 1):
        for i in range(n):
            j = (i + 1) % n
            a, b, c, d = s * n + i, s * n + j, s * n + n + j, s * n + n + i
            faces.extend([((a, b, c), ink(s, i)), ((c, d, a), ink(s, i))])
    # Дно и спинка — веером от середины: спинка чуть выпуклая
    for loop, (y, z) in ((0, (0.77, -0.019)), (5, (0.77, -0.041))):
        points.append((0, y, z))
        faces.extend([((loop * n + i, loop * n + (i + 1) % n, len(points) - 1), bowl) for i in range(n)])
    solid(m, 'Полотно', points, faces)
    turned(m, 'Тулейка', [ring((0, y), (0, 1), w, t) for y, w, t in [(0.503, 0.033, 0.031), (0.55, 0.035, 0.032), (0.6, 0.045, 0.031), (0.636, 0.058, 0.022), (0.652, 0.05, 0.012)]], DARK)
    return m


def sword():
    m = Model('diamond_sword', picture('diamond_sword', sheet(sword=True)))
    base(m, 'stone_sword', lambda us: max(us) < 50)
    outer = [(0, 0.826), (0.076, 0.722), (0.076, 0.138), (0.05, 0.112)]
    inner = [(0, 0.786), (0.05, 0.712), (0.05, 0.146), (0.036, 0.126)]
    around = lambda list_, z: [(x, y, z) for x, y in list_] + [(-x, y, z) for x, y in list_[:0:-1]]
    points, faces, n = [], [], 7
    for z in (1, -1):
        points += around(outer, 0.009 * z) + around(inner, 0.018 * z) + [(0, 0.786, 0.018 * z), (0, 0.126, 0.024 * z)]
    points[0], points[16] = (0, 0.826, 0.001), (0, 0.826, -0.001)
    # Ребро по середине: от острия до гарды
    for z, k in ((1, 0), (-1, 16)):
        points[k + 14] = (0, 0.748, 0.024 * z)
        halves = plan(BLADE, lambda x, y, zz, z=z: 16 + z * x * 300, lambda x, y, zz: (0.826 - y) * DENSITY + 4)
        for i in range(n):
            j = (i + 1) % n
            a, b, c, d = k + i, k + j, k + 7 + j, k + 7 + i
            faces.extend([((a, b, c), strip(EDGE, 29 * i)), ((c, d, a), strip(EDGE, 29 * i))])
        r, l, top, low = [k + 7 + i for i in (0, 1, 2, 3)], [k + 7 + i for i in (0, 6, 5, 4)], k + 14, k + 15
        for s in (r, l):
            faces.extend([((s[0], s[1], top), halves), ((s[1], s[2], low), halves), ((s[1], low, top), halves), ((s[2], s[3], low), halves)])
        faces.append(((r[3], low, l[3]), halves))
    for i in range(n):  # бок между сторонами
        j = (i + 1) % n
        faces.append(((i, j, 16 + j, 16 + i), strip(EDGE, 41 * i)))
    solid(m, 'Клинок', points, faces)
    turned(m, 'Навершие', [ring((0, y), (0, 1), r, r * 0.9) for y, r in [(-0.166, 0.022), (-0.152, 0.036), (-0.136, 0.039), (-0.124, 0.034)]], GEM, GEM)
    return m


def hoe():
    """Форма — точно как у остальных мотыг, меняется только раскраска."""
    px = sheet(lambda x, y: 0, rings=True)
    u, w = 0, 70  # полосы камня у мотыги: светлая, тёмная, кромка, лицо
    paint(px, (u, 39, w, 13), TEAL, lambda x, y: 5.4, 4, 3, 2.2)
    paint(px, (u, 52, w, 12), TEAL, lambda x, y: 1.8, 4, 3, 2.0)
    paint(px, (u, 64, w, 11), TEAL, lambda x, y: 7.1, 4, 4, 2.2)
    paint(px, (u, 75, w, 53), TEAL, lambda x, y: 3.4, 4, 3, 2.8)
    m = Model('diamond_hoe', picture('diamond_hoe', px))
    base(m, 'iron_hoe', whole=True)
    return m


# ---------- бутылка: стекло, пробка с шнурком. Форма полости повторена в crates/client/src/flask.rs
def bottle():
    px = np.zeros((64, 64, 4), 'f')
    for y in range(64):
        for x in range(64):
            c, a = 0xbfe9f2, 0.2
            if x % 8 == 0:
                c, a = 0xe9fdff, 0.42  # рёбра
            if x in (10, 11, 13) and 8 < y < 56:
                c, a = 0xffffff, 0.4  # блик
            if x in (43, 44) and 14 < y < 46:
                c, a = 0xffffff, 0.3
            if y >= 58:
                c, a = 0x9fd3df, 0.6  # толстое дно и венчик
            px[y, x] = (*rgb(c), a)
    glass = Model('bottle_glass', picture('bottle_glass', px), 64)
    profile = [(0.0, 0.054), (0.012, 0.066), (0.172, 0.066), (0.206, 0.048), (0.228, 0.026), (0.272, 0.024), (0.276, 0.032), (0.294, 0.032)]

    def around(face, corners, n):
        thick = max(c[1] for c in corners) <= 0.0121 or min(c[1] for c in corners) >= 0.271
        k = face % 8
        left = k * 8
        ys = [c[1] for c in corners]
        if max(ys) - min(ys) < 1e-5:
            return [(20 + c[0] * 80, 61 + c[2] * 20) for c in corners]
        out = []
        for i, c in enumerate(corners):
            v = 62.5 - 4 * (c[1] - min(ys)) / (max(ys) - min(ys)) if thick else 57 - c[1] / 0.294 * 54
            out.append((left + (0.1 if i in (0, 3) else 7.9), v))
        return out

    glass.loft('Стекло', [ring((0, y), (0, 1), r, r) for y, r in profile] + [ring((0, y), (0, 1), r, r) for y, r in [(0.294, 0.021), (0.262, 0.019)]], around, False)
    glass.add('Дно', ring((0, 0.0), (0, 1), 0.054, 0.054), [tuple(range(8))], around, False)

    cork = Model('bottle_cork', picture('bottle_cork', cork_picture()), 32)
    side = lambda face, corners, n: [(1 + (c[0] + c[2] + 0.06) * 120 % 14, 14 - (c[1] - 0.25) * 110) if abs(n[1]) < 0.7 else (8 + c[0] * 200, 7 + c[2] * 200) for c in corners]
    cork.loft('Пробка', [ring((0, y), (0, 1), r, r) for y, r in [(0.254, 0.018), (0.294, 0.0205), (0.33, 0.0235), (0.337, 0.02)]], side)
    band = lambda face, corners, n: [(17 + (c[0] * 90 + c[2] * 90 + 7) % 14, 8 - (c[1] - 0.24) * 300) for c in corners]
    glass_cord = Model('bottle_cord', cork.material, 32)
    glass_cord.loft('Шнурок', [ring((0, y), (0, 1), r, r) for y, r in [(0.232, 0.026), (0.236, 0.031), (0.246, 0.031), (0.25, 0.026)]], band, False)
    return [glass, cork, glass_cord]


def cork_picture():
    px = np.ones((32, 32, 4), 'f')
    dots = rng.random((32, 32))
    for y in range(32):
        for x in range(32):
            c = [0xa77548, 0xb98755, 0xc99a66][int(dots[y, x] * 2.99)] if x < 16 else [0xa88a56, 0xd2b67c, 0xeed9a4][(x + 2 * y) // 2 % 3]
            if x < 16 and dots[y, x] > 0.94:
                c = 0x7c5230
            px[y, x, :3] = rgb(c)
    return px


made = [pickaxe(), axe(), shovel(), sword(), hoe()] + bottle()
for i, m in enumerate(made):
    m.write()
    for o in m.box.objects:
        o.location.x = min(i, 5) * 0.75
bpy.context.preferences.filepaths.save_version = 0
(root / 'art').mkdir(exist_ok=True)
for area in bpy.context.screen.areas:
    if area.type == 'VIEW_3D':
        space = area.spaces.active
        space.overlay.show_overlays = False
        space.shading.type, space.shading.color_type = 'SOLID', 'TEXTURE'
        space.region_3d.view_distance = 4.5
        space.region_3d.view_location = (1.8, 0, 0.4)
        space.region_3d.view_rotation = (0.7071, 0.7071, 0, 0)
bpy.ops.wm.save_as_mainfile(filepath=str(root / 'art/diamond-tools.blend'), compress=True)
