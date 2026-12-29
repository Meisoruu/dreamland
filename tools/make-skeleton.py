"""blender -b --factory-startup -P tools/make-skeleton.py (из корня проекта).
Меч берётся готовым: его делает tools/make-blunt-sword.py из обычного каменного меча."""
import bpy
import json
import random
import subprocess
from mathutils import Quaternion, Vector
from pathlib import Path

root = Path(__file__).resolve().parents[1]
models = root / 'game/models'
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.fps = 30
scene.view_settings.view_transform = 'Standard'
random.seed(54)

# Плитки 16x16, строки сверху вниз. Выщерблины на кости, ткань, слоистый сланец.
bone, ivory, joint, dark, cloth, hem, brass, hide, slate, edge, steel, iris, face, tooth, crack, ember = range(16)
palette = ['e1d5b6','fff3d2','ae9270','221c25','a33429','e96936','e4a952','553137',
           '555b70','b5c4c9','838fa0','96ffff','e9ddbf','ede1c3','343442','28efec']
def rgb(h):
    return tuple(bytes.fromhex(h))
def pixel(t,x,y):
    v = random.choice([0,0,0,.03,-.045,-.08])
    if t in [cloth,hem,hide]:
        v -= .21 if y%6 == 5 else .10 if (x+y)%4 == 0 else 0
    elif t in [slate,edge,steel]:
        if (x+2*y)%13 < 3: v -= .15
        if x in [0,15]: v += .14
    elif t == face:
        # Шов акцентирован охристым краем, тень вокруг глазниц.
        if (x,y) in [(10,0),(10,1),(9,2),(9,3),(10,4),(8,3),(7,3),(11,5),(1,12),(2,13),(2,14)]:
            return rgb('836854')
        if (x,y) in [(11,1),(10,2),(10,3),(11,4),(3,14)]: return rgb('fff7da')
        if y>=7 and (1<=x<=6 or 9<=x<=14) and y<=13: v-=.32
        if y>=14 and x in (7,8): return rgb('312333')
    elif t in [iris,ember]: return rgb(palette[t])
    elif t == tooth and x in (0,15): v-=.3
    if t in (bone,ivory,joint,face,tooth):
        if y>13: v-=.11
        if y==0: v+=.1
        if random.random()<.032: v-=.19
    return [max(0,min(255,round(c*(1+v)))) for c in rgb(palette[t])]

img=bpy.data.images.new('Ossuary • 16 px',64,64,alpha=True)
pixels=[]
for y in reversed(range(64)):
    for x in range(64):
        pixels.extend([c/255 for c in pixel((y//16)*4+x//16,x%16,y%16)]+[1])
img.pixels.foreach_set(pixels)
img.filepath_raw=str(models/'skeleton.png')
img.file_format='PNG'
img.save()
img.pack()
img.filepath_raw='//../game/models/skeleton.png'
mat=bpy.data.materials.new('Miner • painted atlas')
if not mat.use_nodes: mat.use_nodes=True
tree=mat.node_tree
tex=tree.nodes.new('ShaderNodeTexImage')
tex.image=img
tex.interpolation='Closest'
tex.location=(-400,270)
tree.links.new(tex.outputs[0],tree.nodes.get('Principled BSDF').inputs['Base Color'])
eyes=mat.copy()
eyes.name='Cold fire'
eye_nodes=eyes.node_tree
surface=eye_nodes.nodes.get('Principled BSDF')
eye_nodes.links.new(next(n for n in eye_nodes.nodes if n.type=='TEX_IMAGE').outputs[0],surface.inputs['Emission Color'])
energy=surface.inputs['Emission Strength']
data={}
def joint_at(name,parent,x,y,z):
    global boxes
    boxes=[]
    data[name]=[parent,[x,y,z],boxes]
def box(*args): boxes.append(list(args))

joint_at('pelvis',None,0,11.9,0)
box(joint,0,.2,-.35,4.8,2.1,2.3)
box(hide,0,1,0,6.4,1.22,3.8)
box(brass,.5,1,2,1.7,1.1,.45)
box(dark,.5,1,2.25,.87,.57,.12)
for s in [-1,1]: box(bone,2.2*s,0,.1,1.85,1.9,2.95)
joint_at('spine','pelvis',0,1.4,-.5)
box(joint,0,1.5,0,1.48,3.3,1.35)
for y in [.65,1.95]: box(bone,0,y,0,2,.84,2.2)
joint_at('ribs','spine',0,3,0)
box(joint,0,3.55,-1.25,1.8,7.8,1.32)
box(bone,0,3.9,2.25,1.12,4.9,.8)
for i,w in enumerate([2.65,3.35,3.65,3.35]):
    y=.67+i*1.66
    box(bone,0,y+.25,-1.42,2*w,.92,1)
    for s in [-1,1]:
        box(bone,s*w,y,.28,.92,.92,4.07)
        if i or s>0:
            box(ivory,s*(w/2+.2),y-.22,2.03,w-.15,.94,.94)
box(cloth,0,6.66,.08,8.45,1.42,5.2)
box(hem,0,7.28,.1,7.92,.43,5)
box(cloth,-.65,5.84,2.71,4.87,1.19,.79)
box(cloth,-1.17,4.89,2.62,2.59,1.07,.62)
box(brass,2.85,6.43,2.66,1.37,1.37,.6)
box(ember,2.85,6.43,3,.65,.65,.19)
box(hide,2.7,3.98,-2,1.52,5.1,.51)
joint_at('skull','ribs',0,7.9,0)
box(bone,0,3.83,-.48,7.52,5.34,6.04)
box(face,0,3.83,2.78,7.54,5.36,.6)
box(ivory,0,6.57,-.19,6.48,.83,5.63)
box(dark,0,1.63,3.16,.85,1.06,.41)
for s in [-1,1]:
    box(dark,1.91*s,3.05,3.11,2.48,2.12,.44)
    box(joint,s*1.68,4.15,3.22,2.5,.33,.65)
    box(ivory,s*2.06,4.5,3.32,2.67,.52,.61)
    box(bone,s*3.02,1.91,2.91,1.36,1.15,1.39)
    box(ember,1.78*s,2.97,3.35,1.01,.91,.13,True)
    box(iris,1.78*s,2.98,3.46,.49,.65,.14,True)
    for i in range(2): box(tooth,s*(.46+i*.97),.96,2.89,.81,1.04-i*.23,1.02)
joint_at('jaw','skull',0,1.34,-.65)
box(bone,0,-1.35,3.34,4.66,.93,1.33)
for s in [-1,1]:
    box(joint,2.21*s,-.79,1.68,.83,1.79,3.71)
for x in [-1,0,1]: box(tooth,x,-.65,3.7,.77,.66,.69)
for i,s in enumerate([-1,1]):
    joint_at('arm'+str(i),'ribs',4.85*s,6.26,.06)
    box(bone,0,-.1,0,2.24,2.06,2.33)
    box(bone,0,-2.85,0,1.17,4.77,1.27)
    box(joint,0,-5.21,0,1.86,1.24,1.61)
    if i==0:
        box(slate,0,.16,0,2.87,1.91,3.3)
        box(steel,0,1,0,2.21,.67,2.66)
        box(brass,0,-.81,0,2.95,.36,3.35)
    joint_at('fore'+str(i),'arm'+str(i),0,-5.6,0)
    for side in [-1,1]: box(bone if side==s else joint,.54*side,-2.37,.16*side,.73,4.89,.86)
    box(hide if not i else bone,0,-4.47,0,2.06,1.59,1.62)
    box(brass if not i else joint,0,-5,0,2.15,.37,1.7)
    joint_at('hand'+str(i),'fore'+str(i),0,-5.2,0)
    box(bone,0,-.93,0,1.86,1.48,1.03)
    for x in [-.68,0,.68]: box(ivory,x,-2.11,.31,.53,1.34,.7)
    box(joint,-s*.89,-1.3,.86,.63,1.18,.66)
    joint_at('thigh'+str(i),'pelvis',2*s,-.5,0)
    box(bone,0,-2.66,0,1.53,5.21,1.51)
    box(joint,0,-5.19,0,1.94,1.57,1.79)
    box(ivory,0,-5.27,.87,1.52,1.4,.83)
    joint_at('shin'+str(i),'thigh'+str(i),0,-5.4,0)
    box(bone,-s*.32,-2.69,.14,1.13,4.98,1.19)
    box(joint,s*.76,-2.53,-.33,.57,4.85,.62)
    box(hide if i else bone,0,-4.63,0,1.87,1.38,1.75)
    joint_at('foot'+str(i),'shin'+str(i),0,-5.4,0)
    box(joint,0,-.27,.59,2.08,1.17,3.06)
    for x in [-.55,.55]: box(ivory,x,-.4,2.83,.94,.88,2.02)
joint_at('sword','hand0',0,-1.42,.72)
sword=json.loads((models/'blunt_stone_sword.json').read_text())['data']['attributes']


# Системы координат: +Z игры соответствует -Y Blender.
def xyz(x,y,z): return (x,-z,y)
objects={}
exported={}
for name,(parent,at,parts) in data.items():
    pivot=bpy.data.objects.new(name,None)
    pivot.empty_display_size=.45
    scene.collection.objects.link(pivot)
    if parent: pivot.parent=objects[parent]
    objects[name]=pivot
    pivot.location=xyz(*at)
    exported[name]=[parent,at,[]]
    if name=='sword':
        # Готовая сетка в блоках, а скелет в 1/16 блока
        at=sword['position']['array']
        n=len(at)//3
        mesh=bpy.data.meshes.new('Тупой каменный меч')
        mesh.from_pydata([xyz(*at[i*3:i*3+3]) for i in range(n)],[],[(i,i+1,i+2) for i in range(0,n,3)])
        layer=mesh.uv_layers.new(name='UV')
        for i,loop in enumerate(mesh.loops):
            u,v=sword['uv']['array'][loop.vertex_index*2:loop.vertex_index*2+2]
            layer.data[i].uv=(u,1-v)
        blade=mat.copy()
        blade.name='Тупой каменный меч'
        picture=bpy.data.images.load(str(models/'blunt_stone_sword.png'))
        picture.pack()
        picture.filepath_raw='//../game/models/blunt_stone_sword.png'
        next(k for k in blade.node_tree.nodes if k.type=='TEX_IMAGE').image=picture
        mesh.materials.append(blade)
        obj=bpy.data.objects.new('Тупой каменный меч',mesh)
        scene.collection.objects.link(obj)
        obj.parent=pivot
        obj.scale=(16,16,16)
        # Коробка вокруг меча: по ней он ложится на пол
        low,high=[[round(16*pick(at[k::3]),2) for k in range(3)] for pick in (min,max)]
        exported[name].append([0,*[round((a+b)/2,2) for a,b in zip(low,high)],*[round(b-a,2) for a,b in zip(low,high)]])
    for tile,x,y,z,w,h,d,*flags in parts:
        bpy.ops.mesh.primitive_cube_add(size=1)
        obj=bpy.context.object
        obj.name=name+' • '+str(tile)
        obj.parent=pivot
        obj.location=xyz(x,y,z)
        obj.scale=(w,d,h)
        obj.data.materials.append(eyes if flags else mat)
        obj.data.uv_layers.active.name='Atlas'
        for poly in obj.data.polygons:
            n=poly.normal
            for k in poly.loop_indices:
                v=obj.data.vertices[obj.data.loops[k].vertex_index].co
                u=v.x*(-n.y) if n.y else v.y*n.x if n.x else v.x
                a=v.z if not n.z else v.y*n.z
                obj.data.uv_layers.active.data[k].uv=((tile%4+.5+u*.993)/4,1-(tile//4+.5-a*.993)/4)
        loc=obj.location
        exported[name][2].append([tile,*[round(a,4) for a in (loc.x,loc.z,-loc.y,*obj.scale.xzy)],*flags])
out='// Blender — tools/make-skeleton.py. Суставы и кубы в 1/16 блока. У меча вместо кубов сетка\n// blunt_stone_sword.json, здесь только коробка вокруг неё.\nexport const skeletonModel = {\n'
for name,row in exported.items():
    out+='  '+name+': '+json.dumps(row,separators=(',',':'))+',\n'
(root/'game/js/skeleton-model.js').write_text(out+'};\n',encoding='utf8')
print('Cubes',sum(len(r[2]) for r in exported.values()))
# Берём анимацию из той же функции, которая двигает модель на клиенте.
preview=json.loads(subprocess.check_output(['node','tools/skeleton-preview.mjs'],cwd=root))
scene.frame_end=len(preview['frames'])
for f,state in preview['markers'].items():
    scene.timeline_markers.new(state,frame=int(f))
for f,brightness in enumerate(preview['light'],1):
    energy.default_value=brightness*2.3
    energy.keyframe_insert(data_path='default_value',frame=f)
for name,pivot in objects.items():
    pivot.rotation_mode='QUATERNION'
    previous=None
    children=[(obj,obj.location.copy(),obj.scale.copy()) for obj in pivot.children if obj.type=='MESH']
    if name=='hand0':
        for obj,loc,size in children:
            if loc.z < -2:
                loc.y,loc.z=-.85,-1.88
                obj.rotation_euler.x=-.96
    for f,pose in enumerate(preview['frames'],1):
        position,rotation,scale=pose[name]
        pivot.location=position
        q=Quaternion(rotation)
        if previous and previous.dot(q)<0: q.negate()
        pivot.rotation_quaternion=q
        previous=q
        pivot.keyframe_insert(data_path='location',frame=f)
        pivot.keyframe_insert(data_path='rotation_quaternion',frame=f)
        # Уменьшаем сами детали при рассыпании, чтобы не сдвигать дочерние суставы.
        for obj,loc,size in children:
            k=scale
            if obj.active_material==eyes:
                k*=min(1,preview['light'][f-1]*2)
            elif f>1 and scale==1 and f<scene.frame_end and preview['frames'][f][name][2]==1:
                continue
            obj.scale=size*k
            obj.location=loc*k
            obj.keyframe_insert(data_path='scale',frame=f)
            obj.keyframe_insert(data_path='location',frame=f)
scene.frame_set(119)
bpy.ops.object.select_all(action='DESELECT')
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        space=area.spaces.active
        space.overlay.show_overlays=False
        space.shading.type='SOLID'
        space.shading.color_type='TEXTURE'
        region=space.region_3d
        region.view_distance=40
        region.view_location=(0,0,15)
        region.view_rotation=Vector((.34,1,-.09)).to_track_quat('-Z','Y')
bpy.context.preferences.filepaths.save_version=0
(root/'art').mkdir(exist_ok=True)
bpy.ops.wm.save_as_mainfile(filepath=str(root/'art/mine-skeleton.blend'),compress=True)

