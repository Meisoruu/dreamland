"""Снимки коровы прямо из Cow.blend — чистые цвета картинки, без света и сглаживания, камера автора.

blender --background --factory-startup <art/Cow>/Cow.blend --python-exit-code 1 --python golden/cow_shots.py -- <куда> [размер] [шаг] [доля/всего]

Сам Cow.blend не меняется: рисует Workbench, ничего не сохраняется. Снимки сверяет `dreamland --cow --play` (приказ
`cowmatch`): тот же кадр рисует игра. Для сторон — ещё шесть видов первого кадра Idle.
"""

import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

args = sys.argv[sys.argv.index("--") + 1 :]
out = Path(args[0])
size = int(args[1]) if len(args) > 1 else 256
step = int(args[2]) if len(args) > 2 else 1
part, parts = (int(v) for v in args[3].split("/")) if len(args) > 3 else (0, 1)

scene = bpy.context.scene
rig = bpy.data.objects["Cow"]
r = scene.render
r.engine = "BLENDER_WORKBENCH"
r.resolution_x = r.resolution_y = size
r.resolution_percentage = 100
r.film_transparent = True
r.image_settings.file_format = "PNG"
r.image_settings.color_mode = "RGBA"
r.dither_intensity = 0
shading = scene.display.shading
shading.light = "FLAT"
shading.color_type = "TEXTURE"
shading.show_shadows = shading.show_cavity = shading.show_object_outline = shading.show_specular_highlight = False
shading.show_backface_culling = False
scene.display.render_aa = "OFF"
scene.view_settings.view_transform = "Standard"
scene.view_settings.look = "None"
scene.view_settings.exposure = 0
scene.view_settings.gamma = 1


def shoot(name):
    r.filepath = str(out / name)
    bpy.ops.render.render(write_still=True)


out.mkdir(parents=True, exist_ok=True)
slot = rig.animation_data.action_slot if hasattr(rig.animation_data, "action_slot") else None
for track in rig.animation_data.nla_tracks:
    track.mute = True
todo = []
for action in sorted(bpy.data.actions, key=lambda a: a.name):
    first, last = (round(v) for v in action.frame_range)
    todo += [(action, first, k) for k in range(first, last + 1, step)]
done = 0
for n, (action, first, k) in enumerate(todo):
    if n % parts != part:
        continue
    if rig.animation_data.action != action:
        rig.animation_data.action = action
        if hasattr(action, "slots") and len(action.slots):
            rig.animation_data.action_slot = action.slots[0]
    scene.frame_set(k)
    shoot(f"{action.name}-{k - first + 1:03}.png")
    done += 1
if part == 0:
    idle = bpy.data.actions["Idle"]
    rig.animation_data.action = idle
    if hasattr(idle, "slots") and len(idle.slots):
        rig.animation_data.action_slot = idle.slots[0]
    scene.frame_set(round(idle.frame_range[0]))
    corners = [o.matrix_world @ v.co for o in bpy.data.objects if o.type == "MESH" for v in o.data.vertices]
    middle = (Vector(map(min, zip(*corners))) + Vector(map(max, zip(*corners)))) / 2
    camera = scene.camera
    camera.data.ortho_scale = 2.35 / 0.625
    # Куда смотрит камера и где у неё верх
    sides = {
        "спереди": ((0, 1, 0), (0, 0, 1)), "сзади": ((0, -1, 0), (0, 0, 1)),
        "слева": ((-1, 0, 0), (0, 0, 1)), "справа": ((1, 0, 0), (0, 0, 1)),
        "сверху": ((0, 0, -1), (0, -1, 0)), "снизу": ((0, 0, 1), (0, 1, 0)),
    }
    for name, (look, up) in sides.items():
        look, up = Vector(look), Vector(up)
        right = look.cross(up)
        turn = Matrix((right, up, -look)).transposed()
        camera.matrix_world = Matrix.Translation(middle - look * 9) @ turn.to_4x4()
        bpy.context.view_layer.update()
        shoot(f"side-{name}.png")
print(f"SHOTS {done} из {len(todo)}")
