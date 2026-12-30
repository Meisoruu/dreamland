# Эталон коровы: снимает сам Blender с Cow.blend, а не игра. Игровой код здесь не участвует.
#
#   blender --background --factory-startup <папка>/Cow.blend --python-exit-code 1 --python golden/cow.py -- <папка> [--new]
#
# Пишет golden/cow/manifest.json и golden/cow/poses.bin.gz. Готовый эталон не трогает: без --new только сверяет
# с собой и говорит, что изменилось. Исходные файлы открываются на чтение и не сохраняются.
#
# poses.bin.gz: кадр за кадром по клипам в порядке манифеста, потом середины между кадрами. Числа — i32, разность с
# прошлым кадром, единицы — в манифесте. Кадр: кости (место 3, кватернион xyzw 4, размер 3 — относительно родителя),
# кости (матрица 3×4 построчно — в системе модели), вершины (3). Середина: только кости относительно родителя.
import gzip
import hashlib
import json
import struct
import sys
from array import array
from pathlib import Path

import bpy
from mathutils import Matrix

UNIT, POINT = 1e-6, 1e-5  # кости и вершины
MESHES = ["Cow.Coat", "Cow.Expression", "Cow.Head", "Cow.Legs"]
HERE = Path(__file__).resolve().parent / "cow"

args = sys.argv[sys.argv.index("--") + 1 :]
source, new = Path(args[0]), "--new" in args
if Path(bpy.data.filepath).resolve() != (source / "Cow.blend").resolve():
    raise SystemExit(f"открыт {bpy.data.filepath}, а нужен {source / 'Cow.blend'}")
scene, rig = bpy.context.scene, bpy.data.objects["Cow"]
if any(abs(rig.matrix_world[i][k] - (i == k)) > 1e-9 for i in range(4) for k in range(4)):
    raise SystemExit("скелет сдвинут: эталон считается в системе модели")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def curves(action):
    return [c for layer in action.layers for strip in layer.strips for bag in strip.channelbags for c in bag.fcurves]


def bone_of(curve):
    return curve.data_path.split('"')[1]


def r(v, n=7):
    return round(v, n) + 0.0


# --- Что написано в GLB: разбор отдельный от игрового, только для манифеста
def glb(path):
    raw = path.read_bytes()
    magic, version, size = struct.unpack_from("<4sII", raw)
    assert magic == b"glTF" and version == 2 and size == len(raw)
    n = struct.unpack_from("<I", raw, 12)[0]
    doc, data = json.loads(raw[20 : 20 + n]), raw[28 + n :]

    def part(view):
        v = doc["bufferViews"][view]
        return data[v.get("byteOffset", 0) : v.get("byteOffset", 0) + v["byteLength"]]

    def read(i):
        a = doc["accessors"][i]
        wide = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]
        kind = {5121: "B", 5123: "H", 5126: "f"}[a["componentType"]]
        return list(struct.unpack_from(f"<{a['count'] * wide}{kind}", part(a["bufferView"]), a.get("byteOffset", 0)))

    return doc, part, read


doc, part, read = glb(source / "Cow.glb")
nodes, skin = doc["nodes"], doc["skins"][0]
names = [nodes[j]["name"] for j in skin["joints"]]
parent_of = {c: i for i, n in enumerate(nodes) for c in n.get("children", [])}


def digest(numbers):
    return hashlib.sha256(array("f", numbers).tobytes()).hexdigest()


def primitive(mesh, p):
    a = p["attributes"]
    joints, weights = read(a["JOINTS_0"]), read(a["WEIGHTS_0"])
    most = [max(range(4), key=lambda k: weights[v * 4 + k]) for v in range(len(weights) // 4)]
    return {
        "mesh": mesh["name"],
        "material": doc["materials"][p["material"]]["name"],
        "vertices": len(weights) // 4,
        "triangles": len(read(p["indices"])) // 3,
        "indices": hashlib.sha256(array("H", read(p["indices"])).tobytes()).hexdigest(),
        "positions": digest(read(a["POSITION"])),
        "normals": digest(read(a["NORMAL"])),
        "uv": digest(read(a["TEXCOORD_0"])),
        "weights": digest(weights),
        "rigid": all(weights[v * 4 + k] == (k == m) for v, m in enumerate(most) for k in range(4)),
        "bones": sorted({names[joints[v * 4 + m]] for v, m in enumerate(most)}),
    }


def clip(a):
    times, kinds = {}, {}
    for c in a["channels"]:
        s = a["samplers"][c["sampler"]]
        times.setdefault(digest(read(s["input"])), read(s["input"]))
        key = (c["target"]["path"], s.get("interpolation", "LINEAR"))
        kinds.setdefault(key, []).append(nodes[c["target"]["node"]]["name"])
    assert len(times) == 1, f"{a['name']}: у дорожек разное время"
    keys = next(iter(times.values()))
    assert all(abs(t * 30 - i) < 1e-4 for i, t in enumerate(keys)), f"{a['name']}: ключи не по кадрам"
    of = bpy.data.actions[a["name"]]
    return {
        "name": a["name"],
        "frames": len(keys),
        "duration": keys[-1],
        "loop": of.use_cyclic,
        "times": next(iter(times)),
        "channels": {f"{path} {how}": len(who) for (path, how), who in sorted(kinds.items())},
        "step": sorted({b for (_, how), who in kinds.items() if how == "STEP" for b in who}),
    }


# --- Поза из Blender: после скелета, IK и модификаторов
def pose():
    """Кость относительно родителя и в системе модели"""
    out_local, out_global = [], []
    for name in names:
        b = rig.pose.bones[name]
        m = b.matrix
        local = (b.parent.matrix.inverted() @ m) if b.parent else m
        at, turn, size = local.decompose()
        out_local.append((at.copy(), turn.copy(), size.copy()))
        out_global.append(m.copy())
    return out_local, out_global


def points(graph):
    out = []
    for name in MESHES:
        made = bpy.data.objects[name].evaluated_get(graph)
        mesh = made.to_mesh()
        for v in mesh.vertices:
            out.extend(v.co)
        made.to_mesh_clear()
    return out


def flat(local):
    return [v for at, q, size in local for v in (*at, q.x, q.y, q.z, q.w, *size)]


def coded(numbers, unit):
    return [round(v / unit) for v in numbers]


FACES = sorted(n for n in names if n.startswith("Face."))


def face(local):
    """Какая маска видна. Ровно одна: иначе это ошибка самого рисунка"""
    seen = [n for n in FACES if min(local[names.index(n)][2]) > 0.5]
    assert len(seen) == 1, f"видно масок: {seen}"
    pupils = [min(local[names.index(n)][2]) > 0.5 for n in ("Pupil.L", "Pupil.R")]
    assert pupils[0] == pupils[1]
    return seen[0].removeprefix("Face."), pupils[0]


clips = [clip(a) for a in doc["animations"]]
shots, halves, before = bytearray(), bytearray(), {}


def push(to, key, numbers):
    was = before.get(key)
    if was is None:
        was = [0] * len(numbers)
    to.extend(array("i", [a - b for a, b in zip(numbers, was)]).tobytes())
    before[key] = numbers


for c in clips:
    action = bpy.data.actions[c["name"]]
    assert tuple(action.frame_range) == (1, c["frames"]), c["name"]
    rig.animation_data.action = action
    rig.animation_data.action_slot = action.slots[0]
    # Что в Blender переключается без перехода (Constant) — независимо от GLB
    held = {bone_of(f) for f in curves(action) if all(k.interpolation == "CONSTANT" for k in f.keyframe_points)}
    c["held"] = sorted(b for b in held if b in names)
    last, faces, low = None, [], []
    for frame in range(1, c["frames"] + 1):
        scene.frame_set(frame)
        graph = bpy.context.evaluated_depsgraph_get()
        local, whole = pose()
        push(shots, "local", coded(flat(local), UNIT))
        push(shots, "whole", coded([m[i][k] for m in whole for i in range(3) for k in range(4)], UNIT))
        push(shots, "points", coded(points(graph), POINT))
        look, pupils = face(local)
        faces.append(look + ("+" if pupils else ""))
        if last:
            # Середина между кадрами: Blender сам ведёт кватернион по дуге, остальное — по прямой
            mid = []
            for name, (a, q, s), (a2, q2, s2) in zip(names, last, local):
                if name in held:
                    mid.append((a, q, s))
                else:
                    if q.dot(q2) < 0:
                        q2 = -q2
                    mid.append((a.lerp(a2, 0.5), q.slerp(q2, 0.5), s.lerp(s2, 0.5)))
            push(halves, "half", coded(flat(mid), UNIT))
        last = local
    runs = []
    for f, name in enumerate(faces, 1):
        if not runs or runs[-1][1] != name:
            runs.append([f, name])
    c["faces"] = runs

# --- Геометрия Blender: каждая грань с углами — чтобы сверить модель, а не только позы
polygons, start = [], 0
for name in MESHES:
    o = bpy.data.objects[name]
    me = o.data
    uv = me.uv_layers.active.data
    for p in me.polygons:
        polygons.append(
            {
                "mesh": name,
                "material": me.materials[p.material_index].name,
                "bone": o.vertex_groups[me.vertices[p.vertices[0]].groups[0].group].name,
                "points": [start + v for v in p.vertices],
                "uv": [[r(uv[i].uv.x), r(uv[i].uv.y)] for i in p.loop_indices],
                "normal": [r(v) for v in p.normal],
            }
        )
    start += len(me.vertices)
rest = [[r(v) for v in x.co] for name in MESHES for x in bpy.data.objects[name].data.vertices]


def pixels(image):
    data = array("f", [0.0]) * (image.size[0] * image.size[1] * 4)
    image.pixels.foreach_get(data)
    row = image.size[0] * 4
    rows = [data[i : i + row] for i in range(0, len(data), row)]
    return hashlib.sha256(bytes(round(v * 255) for line in reversed(rows) for v in line)).hexdigest()


files = [f"Cow{e}" for e in (".blend", ".glb", ".fbx", "_Texture.png", "_Expressions.png")]
files += sorted(str(p.relative_to(source)).replace("\\", "/") for d in ("Preview", "GIF") for p in (source / d).rglob("*.*"))
manifest = {
    "made": f"Blender {bpy.app.version_string}, golden/cow.py",
    "files": {f: sha(source / f) for f in files},
    "units": {"bones": UNIT, "points": POINT},
    "fps": scene.render.fps,
    "meshes": len(doc["meshes"]),
    "triangles": sum(len(read(p["indices"])) // 3 for m in doc["meshes"] for p in m["primitives"]),
    "blenderBones": len(rig.data.bones),
    "bones": [
        {
            "name": names[i],
            "parent": nodes[parent_of[j]]["name"] if nodes[parent_of[j]]["name"] in names else None,
            "blenderParent": rig.data.bones[names[i]].parent.name if rig.data.bones[names[i]].parent else None,
            "rest": [r(rig.data.bones[names[i]].matrix_local[a][b]) for a in range(3) for b in range(4)],
            "inverseBind": [r(v) for v in read(skin["inverseBindMatrices"])[i * 16 : i * 16 + 16]],
        }
        for i, j in enumerate(skin["joints"])
    ],
    "primitives": [primitive(m, p) for m in doc["meshes"] for p in m["primitives"]],
    "materials": [
        {
            "name": m["name"],
            "doubleSided": m.get("doubleSided", False),
            "alpha": m.get("alphaMode", "OPAQUE"),
            "image": hashlib.sha256(part(doc["images"][doc["textures"][m["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]]["bufferView"])).hexdigest(),
            "pixels": pixels(bpy.data.images[m["name"] + ".png"]),
            "filter": [doc["samplers"][0]["magFilter"], doc["samplers"][0]["minFilter"]],
        }
        for m in doc["materials"]
    ],
    "clips": clips,
    "rest": rest,
    "polygons": polygons,
}
packed = gzip.compress(bytes(shots + halves), 9, mtime=0)
manifest["poses"] = hashlib.sha256(bytes(shots + halves)).hexdigest()

frames = sum(c["frames"] for c in clips)
print(f"клипов {len(clips)}, кадров {frames}, костей {len(names)}, вершин {len(rest)}, граней {len(polygons)}, {len(packed) >> 10} КБ")
old = HERE / "manifest.json"
if old.exists() and not new:
    was = json.loads(old.read_text("utf-8"))
    diff = [k for k in manifest if json.loads(json.dumps(manifest[k])) != was.get(k)]
    print("эталон не изменился" if not diff else f"РАСХОЖДЕНИЕ с готовым эталоном: {', '.join(diff)}. Переснять: --new")
    raise SystemExit(1 if diff else 0)
HERE.mkdir(exist_ok=True)
old.write_text(json.dumps(manifest, ensure_ascii=False, separators=(",", ":")).replace('},{"', '},\n{"') + "\n", "utf-8", newline="\n")
(HERE / "poses.bin.gz").write_bytes(packed)
print("эталон записан")
