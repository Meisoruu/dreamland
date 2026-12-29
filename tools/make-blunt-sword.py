"""Тупой каменный меч скелета: обычный каменный меч (game/models/stone_sword), только потрёпанный.

blender -b --factory-startup -P tools/make-blunt-sword.py (из корня проекта), потом tools/make-skeleton.py.
Пишет game/models/blunt_stone_sword.json и .png и art/blunt-stone-sword.blend: слева обычный меч, справа
потрёпанный. Сколы — отдельные фигуры в скрытой коллекции «Сколы», они вычитаются модификаторами.
"""
import bmesh
import bpy
import json
import random
import numpy as np
from math import cos, pi, sin
from pathlib import Path

root = Path(__file__).resolve().parents[1]
models = root / 'game/models'
random.seed(31)
rng = np.random.default_rng(31)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.view_settings.view_transform = 'Standard'
SIZE = 128  # сторона текстуры
DENSITY = 166  # точек текстуры на блок, как на клинке


def collection(name):
    c = bpy.data.collections.new(name)
    scene.collection.children.link(c)
    return c


# ---------- текстура: та же, но грязная, тусклая и с трещинами
def picture(name):
    image = bpy.data.images.load(str(models / name))
    data = np.empty(SIZE * SIZE * 4, 'f')
    image.pixels.foreach_get(data)
    return image, data.reshape(SIZE, SIZE, 4)[::-1].copy()  # строки сверху вниз


def spots(cell, share):
    """Пятна из клеток cell×cell, занимают долю share; края рваные."""
    n = SIZE // cell + 2
    coarse = rng.random((n, n)).repeat(cell, 0).repeat(cell, 1)[:SIZE, :SIZE]
    return coarse + rng.random((SIZE, SIZE)) * 0.35 < share * 1.35


def tint(rgb, where, color, k):
    rgb[where] = rgb[where] * (1 - k) + np.array(color) * k


plain, px = picture('stone_sword.png')
rgb = px[..., :3]
yy, xx = np.mgrid[0:SIZE, 0:SIZE]
bevel = (xx >= 32) & (xx < 43) | (xx >= 50) & (xx < 70) & (yy >= 64) & (yy < 75)
leather = (xx >= 50) & (xx < 70) & (yy < 39)
wood = (xx >= 70) & (xx < 97)
rope = xx >= 97
stone = ~(bevel | leather | wood | rope)
grey = rgb.mean(2, keepdims=True)

rgb[stone] *= 0.8
rgb[bevel] = (grey * 0.72)[bevel] * np.array([0.96, 0.99, 1.02])  # заточки больше нет: кромка цвета камня
rgb[bevel & spots(2, 0.2)] *= 1.24
rgb[bevel & spots(3, 0.24)] *= 0.72
tint(rgb, stone & spots(6, 0.2), (0.27, 0.25, 0.2), 0.42)  # въевшаяся земля
tint(rgb, (stone | bevel) & spots(5, 0.1), (0.29, 0.33, 0.2), 0.45)  # мох
rgb[leather] = (rgb * 0.62 + grey * 0.12)[leather]
rgb[leather & spots(3, 0.18)] *= 1.45  # кожа вытерлась
rgb[wood] = (rgb * 0.58 + grey * 0.17)[wood]
rgb[rope] = (rgb * 0.5 + grey * 0.2)[rope]
rgb[rope & spots(4, 0.22)] *= 0.72


def stroke(x, y, steps, color, k=1.0):
    """Ломаная линия в одну точку толщиной: steps — [сдвиг x, сдвиг y, сколько раз]."""
    for dx, dy, n in steps:
        for _ in range(n):
            if 0 <= x < 32 and 0 <= y < SIZE:
                rgb[y, x] = rgb[y, x] * (1 - k) + np.array(color) * k
            x, y = x + dx, y + dy


dark = (0.09, 0.09, 0.11)
# Старые трещины расползлись, появились новые
stroke(27, 26, [(1, -1, 2), (1, 0, 2)], dark)
stroke(20, 36, [(0, 1, 3), (-1, 1, 2), (-1, 0, 2), (0, 1, 4)], dark)
stroke(18, 41, [(1, 1, 3), (0, 1, 2)], dark)
stroke(5, 110, [(-1, 0, 2), (-1, 1, 2)], dark)
stroke(12, 102, [(1, -1, 2), (0, -1, 3), (1, 0, 1), (0, -1, 2)], dark)
stroke(31, 72, [(-1, 0, 3), (-1, 1, 2), (0, 1, 3), (-1, 0, 2), (0, 1, 2)], dark)
stroke(0, 60, [(1, 0, 2), (1, -1, 3), (0, -1, 2), (1, 0, 2)], dark)
# Царапины от чужих клинков
for x, y, n in [(3, 22, 9), (17, 58, 10), (2, 84, 8), (20, 96, 9), (21, 14, 6)]:
    stroke(x, y, [(1, -1, n)], (0.62, 0.64, 0.66), 0.5)
    stroke(x, y + 1, [(1, -1, n)], (0.12, 0.12, 0.14), 0.4)

worn = bpy.data.images.new('blunt_stone_sword', SIZE, SIZE, alpha=False)
px[..., :3] = rgb.clip(0, 1)
worn.pixels.foreach_set(px[::-1].ravel())
worn.filepath_raw = str(models / 'blunt_stone_sword.png')
worn.file_format = 'PNG'
worn.save()


def material(name, image, file):
    image.pack()
    image.filepath_raw = '//../game/models/' + file
    m = bpy.data.materials.new(name)
    if not m.use_nodes:
        m.use_nodes = True
    tex = m.node_tree.nodes.new('ShaderNodeTexImage')
    tex.image = image
    tex.interpolation = 'Closest'
    tex.location = (-400, 270)
    surface = m.node_tree.nodes.get('Principled BSDF')
    surface.inputs['Roughness'].default_value = 1
    m.node_tree.links.new(tex.outputs[0], surface.inputs['Base Color'])
    return m


old_mat, worn_mat = material('Каменный меч', plain, 'stone_sword.png'), material('Тупой каменный меч', worn, 'blunt_stone_sword.png')

# ---------- обычный меч: разбираем на части. Игра (x, y, z) → Blender (x, −z, y)
source = json.loads((models / 'stone_sword.json').read_text())['data']
flat = {k: v['array'] for k, v in source['attributes'].items()}
index = source['index']['array']
welded, vertex_of, verts = {}, [], []
for i in range(0, len(flat['position']), 3):
    x, y, z = flat['position'][i : i + 3]
    key = (round(x, 5), round(y, 5), round(z, 5))
    if key not in welded:
        welded[key] = len(verts)
        verts.append((x, -z, y))
    vertex_of.append(welded[key])
boss = list(range(len(verts)))


def find(v):
    while boss[v] != v:
        boss[v] = v = boss[boss[v]]
    return v


tris = [index[i : i + 3] for i in range(0, len(index), 3)]
for t in tris:
    a, b, c = (find(vertex_of[v]) for v in t)
    boss[b] = a
    boss[find(c)] = a


def mesh_of(name, chosen, mat):
    used = sorted({vertex_of[v] for t in chosen for v in t})
    place = {v: i for i, v in enumerate(used)}
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([verts[v] for v in used], [], [[place[vertex_of[v]] for v in t] for t in chosen])
    layer = mesh.uv_layers.new(name='UV')
    for poly, t in zip(mesh.polygons, chosen):
        for loop, v in zip(poly.loop_indices, t):
            layer.data[loop].uv = (flat['uv'][v * 2], 1 - flat['uv'][v * 2 + 1])
    mesh.materials.append(mat)
    return mesh


shells = {}
for t in tris:
    shells.setdefault(find(vertex_of[t[0]]), []).append(t)
height = lambda ts, pick: pick(verts[vertex_of[v]][2] for t in ts for v in t)
width = lambda ts: max(verts[vertex_of[v]][0] for t in ts for v in t) - min(verts[vertex_of[v]][0] for t in ts for v in t)
parts, coils, cords = {}, [], []
for ts in shells.values():
    low, high = height(ts, min), height(ts, max)
    if high > 0.7:
        parts['Клинок'] = ts
    elif width(ts) > 0.2:
        parts['Гарда'] = ts
    elif low < -0.14:
        parts['Навершие'] = ts
    elif high - low > 0.2:
        parts['Рукоять'] = ts
    elif len(ts) > 200:
        cords.append(ts)
    else:
        coils.append((low, ts))
rings = [ts for _, ts in sorted(coils, key=lambda c: c[0])]  # витки кожи снизу вверх
assert (len(parts), len(cords), len(rings)) == (4, 2, 6), 'обычный меч изменился: части не узнаны'

before = collection('Обычный каменный меч')
after = collection('Тупой каменный меч')
chips = collection('Сколы')
sample = bpy.data.objects.new('Каменный меч', mesh_of('Каменный меч', tris, old_mat))
sample.location.x = -0.45
before.objects.link(sample)


def part(name, ts):
    o = bpy.data.objects.new(name, mesh_of(name, ts, worn_mat))
    after.objects.link(o)
    return o


# ---------- сколы: неровные призмы поперёк меча; спереди и сзади разные, поэтому слом неровный
STONE, DEEP, RAW_WOOD, FIBRE = (51, 77, 18, 49), (51, 52, 18, 11), (71, 40, 24, 60), (98, 10, 28, 100)


def outward(mesh):
    """Все грани наружу, иначе вычитание не сработает."""
    bm = bmesh.new()
    bm.from_mesh(mesh)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()


def chip(target, outline, depth=(-0.06, 0.06), look=STONE, skew=0.16):
    """outline — контур в плоскости меча [(x, y)…] против часовой; depth — от и до по z."""
    group = chips.children.get('Сколы: ' + target.name)
    if not group:
        group = bpy.data.collections.new('Сколы: ' + target.name)
        chips.children.link(group)
        cut = target.modifiers.new('Сколы', 'BOOLEAN')
        cut.operand_type = 'COLLECTION'
        cut.collection = group
        cut.operation = 'DIFFERENCE'
        cut.solver = 'EXACT'
    n = len(outline)
    cx, cy = (sum(p[i] for p in outline) / n for i in (0, 1))
    points = []
    for z in depth:
        k = 1 + random.uniform(-skew, skew)
        points += [(cx + (x - cx) * k, -z, cy + (y - cy) * k) for x, y in outline]
    faces = [list(range(n)), list(range(2 * n - 1, n - 1, -1))]
    faces += [[(i + 1) % n, i, n + i, n + (i + 1) % n] for i in range(n)]
    mesh = bpy.data.meshes.new('Скол')
    mesh.from_pydata(points, [], faces)
    outward(mesh)
    layer = mesh.uv_layers.new(name='UV')
    u0, v0, w, h = look
    for poly in mesh.polygons:
        normal = poly.normal
        a, b = random.random() * w, random.random() * h
        for loop in poly.loop_indices:
            x, y, z = mesh.vertices[mesh.loops[loop].vertex_index].co
            s = x if abs(normal.y) > 0.7 else y
            t = z if abs(normal.z) < 0.8 else x
            u = u0 + min(w - 0.5, max(0.5, (a + s * DENSITY) % w))
            v = v0 + min(h - 0.5, max(0.5, (b + t * DENSITY) % h))
            layer.data[loop].uv = (u / SIZE, 1 - v / SIZE)
    mesh.materials.append(worn_mat)
    o = bpy.data.objects.new('Скол', mesh)
    o.display_type = 'WIRE'
    group.objects.link(o)


blade = part('Клинок', parts['Клинок'])
# Остриё отломано наискось, уступом
chip(blade, [(-0.12, 0.757), (-0.03, 0.748), (-0.012, 0.77), (0.03, 0.735), (0.046, 0.7), (0.12, 0.69), (0.12, 0.9), (-0.12, 0.9)], skew=0.03)
# Кромки: [сторона, высота, глубина, полувысота скола]
for side, y, deep, half in [
    (-1, 0.64, 0.021, 0.021), (-1, 0.487, 0.031, 0.027), (-1, 0.41, 0.006, 0.008), (-1, 0.283, 0.014, 0.017),
    (1, 0.578, 0.025, 0.026), (1, 0.462, 0.007, 0.009), (1, 0.347, 0.028, 0.021), (1, 0.214, 0.014, 0.012),
]:
    edge = 0.076
    deepest = y + random.uniform(-0.5, 0.5) * half
    outline = [
        (edge + 0.03, y - half * 1.2), (edge + 0.03, y + half * 1.2), (edge - deep * 0.2, y + half),
        (edge - deep, deepest + half * 0.22), (edge - deep * 0.94, deepest - half * 0.2), (edge - deep * 0.25, y - half * 0.85),
    ]
    chip(blade, [(x * side, v) for x, v in (outline if side > 0 else outline[::-1])], look=DEEP if deep > 0.02 else STONE)
# Выбоины на плоскостях: спереди две, сзади одна
for x, y, r, face in [(-0.024, 0.565, 0.02, 1), (0.03, 0.27, 0.017, 1), (0.02, 0.41, 0.021, -1)]:
    ring = [(x + r * cos(a) * (0.75 + 0.35 * random.random()), y + 1.35 * r * sin(a)) for a in [i * pi / 3 for i in range(6)]]
    top = 0.0225 - 0.18 * abs(x)
    chip(blade, ring, (top - 0.007, 0.06) if face > 0 else (-0.06, 0.007 - top), DEEP, 0.05)

guard = part('Гарда', parts['Гарда'])
# Правый конец обломан, левый сбит сверху
chip(guard, [(0.094, 0.05), (0.2, 0.05), (0.2, 0.18), (0.108, 0.18), (0.101, 0.13), (0.111, 0.112), (0.098, 0.093)], look=RAW_WOOD, skew=0.02)
chip(guard, [(-0.2, 0.128), (-0.121, 0.13), (-0.1, 0.16), (-0.2, 0.17)], look=RAW_WOOD)
chip(guard, [(0.05, 0.12), (0.066, 0.129), (0.075, 0.16), (0.044, 0.16)], (0.004, 0.06), RAW_WOOD)

part('Рукоять', parts['Рукоять'])
pommel = part('Навершие', parts['Навершие'])
chip(pommel, [(0.018, -0.16), (0.06, -0.16), (0.06, -0.12), (0.031, -0.12)], look=STONE)

# Один виток кожи потерян, верхний съехал и висит криво
for i, ts in enumerate(rings):
    if i == 3:
        continue
    coil = part(f'Виток {i + 1}', ts)
    if i in (2, 4):
        lift, tilt = (-0.004, 0.13) if i == 2 else (0.003, -0.16)
        for v in coil.data.vertices:
            v.co.z += lift + v.co.x * tilt
            v.co.x *= 1.04
            v.co.y *= 1.05

part('Шнур 1', cords[0])
torn = part('Шнур 2', cords[1])  # второй шнур лопнул спереди
chip(torn, [(-0.075, 0.06), (0.004, 0.06), (0.012, 0.1), (-0.004, 0.118), (-0.075, 0.118)], (0.012, 0.08), FIBRE, 0.03)


# ---------- в игру: готовая сетка со всеми сколами
def leftover(name, points, thick, look):
    """Обрывок: полоска по точкам (x, y, z) — кожа на рукояти и конец лопнувшего шнура."""
    corners, faces = [], []
    for x, y, z in points:
        corners += [(x + a * thick, -(z + b * thick * 0.5), y) for a, b in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]]
    for i in range(len(points) - 1):
        faces += [[i * 4 + k, i * 4 + (k + 1) % 4, i * 4 + 4 + (k + 1) % 4, i * 4 + 4 + k] for k in range(4)]
    last = len(corners) - 4
    faces += [[3, 2, 1, 0], [last, last + 1, last + 2, last + 3]]
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(corners, [], faces)
    outward(mesh)
    layer = mesh.uv_layers.new(name='UV')
    u0, v0 = look
    for poly in mesh.polygons:
        for k, loop in enumerate(poly.loop_indices):
            layer.data[loop].uv = ((u0 + (k in (1, 2)) * thick * DENSITY) / SIZE, 1 - (v0 + poly.index + (k > 1) * 4) / SIZE)
    mesh.materials.append(worn_mat)
    after.objects.link(bpy.data.objects.new(name, mesh))


leftover('Обрывок кожи', [(0.03, -0.012, 0.024), (0.037, -0.03, 0.036), (0.036, -0.062, 0.041), (0.042, -0.088, 0.039)], 0.015, (54, 6))
leftover('Конец шнура', [(0.008, 0.112, 0.036), (-0.002, 0.096, 0.047), (-0.004, 0.07, 0.046), (0.002, 0.05, 0.041)], 0.012, (100, 20))

graph = bpy.context.evaluated_depsgraph_get()
pos, normal, uv = [], [], []
for o in after.objects:
    solid = o.evaluated_get(graph)
    mesh = solid.to_mesh()
    mesh.calc_loop_triangles()
    layer = mesh.uv_layers['UV'].data
    for tri in mesh.loop_triangles:
        if tri.area < 1e-9:
            continue
        for v, loop in zip(tri.vertices, tri.loops):
            x, y, z = mesh.vertices[v].co
            pos += [round(x, 5), round(z, 5), round(-y, 5)]
            normal += [round(a, 3) + 0.0 for a in (tri.normal.x, tri.normal.z, -tri.normal.y)]
            uv += [round(layer[loop].uv.x, 5), round(1 - layer[loop].uv.y, 5)]
    solid.to_mesh_clear()


def attr(size, array):
    return dict(itemSize=size, type='Float32Array', array=array, normalized=False)


geo = dict(type='BufferGeometry', data=dict(attributes=dict(position=attr(3, pos), normal=attr(3, normal), uv=attr(2, uv))))
(models / 'blunt_stone_sword.json').write_text(json.dumps(geo, separators=(',', ':')))
print('Треугольников', len(pos) // 9, 'было', len(tris))

chips.hide_render = True
bpy.context.view_layer.layer_collection.children['Сколы'].hide_viewport = True
for area in bpy.context.screen.areas:
    if area.type == 'VIEW_3D':
        space = area.spaces.active
        space.overlay.show_overlays = False
        space.shading.type = 'SOLID'
        space.shading.color_type = 'TEXTURE'
        space.region_3d.view_distance = 1.9
        space.region_3d.view_location = (-0.22, 0, 0.33)
        space.region_3d.view_rotation = (0.7071, 0.7071, 0, 0)  # спереди
bpy.context.preferences.filepaths.save_version = 0
(root / 'art').mkdir(exist_ok=True)
bpy.ops.wm.save_as_mainfile(filepath=str(root / 'art/blunt-stone-sword.blend'), compress=True)
