import bpy, math, os, sys
from mathutils import Vector
out=os.path.dirname(os.path.abspath(__file__))
variant=sys.argv[-1] if sys.argv[-1] in ('default','slab') else 'default'
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
for m in list(bpy.data.materials): bpy.data.materials.remove(m)
def mat(n,c,em=False):
 m=bpy.data.materials.new(n); m.diffuse_color=(*c,1); m.use_nodes=True
 p=m.node_tree.nodes.get('Principled BSDF'); p.inputs['Base Color'].default_value=(*c,1); p.inputs['Metallic'].default_value=.35; p.inputs['Roughness'].default_value=.36
 if em: p.inputs['Emission Color'].default_value=(*c,1); p.inputs['Emission Strength'].default_value=3
 return m
materials={n:mat(n,c,n=='glow') for n,c in [('primary',(.52,.52,.52)),('secondary',(.22,.24,.25)),('accent',(.065,.075,.08)),('glow',(.05,.8,1.0))]}
# Rig at the center of the three metre hit sphere. Blender Z becomes glTF Y.
a=bpy.data.armatures.new('MechRig'); rig=bpy.data.objects.new('MechRig',a); bpy.context.collection.objects.link(rig); bpy.context.view_layer.objects.active=rig; rig.select_set(True); bpy.ops.object.mode_set(mode='EDIT')
def bone(n,head,tail,parent=None):
 b=a.edit_bones.new(n); b.head=head; b.tail=tail
 if parent: b.parent=a.edit_bones[parent]
for args in [('root',(0,0,0),(0,0,.25),None),('torso',(0,0,0),(0,0,.55),'root'),('head',(0,0,.55),(0,0,1.25),'torso'),('arm.L',(.62,0,.45),(.83,0,-.25),'torso'),('arm.R',(-.62,0,.45),(-.83,0,-.25),'torso'),('leg.L',(.34,0,-.32),(.37,0,-1.25),'root'),('leg.R',(-.34,0,-.32),(-.37,0,-1.25),'root')]: bone(*args)
bpy.ops.object.mode_set(mode='OBJECT'); rig.select_set(False)
def finish(o,n,zone,b):
 o.name=n; o.data.materials.append(materials[zone]); bpy.context.view_layer.objects.active=o
 bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
 vg=o.vertex_groups.new(name=b); vg.add(list(range(len(o.data.vertices))),1,'REPLACE'); mod=o.modifiers.new('Skin','ARMATURE'); mod.object=rig; o.parent=rig
 return o
def box(n,loc,dim,zone,b,bevel=.07,rot=None):
 bpy.ops.mesh.primitive_cube_add(size=1,location=loc); o=bpy.context.object; o.dimensions=dim
 bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
 if bevel:
  mod=o.modifiers.new('Machined edges','BEVEL'); mod.width=bevel; mod.segments=2; bpy.context.view_layer.objects.active=o; bpy.ops.object.modifier_apply(modifier=mod.name)
 if rot: o.rotation_euler=rot
 return finish(o,n,zone,b)
def sphere(n,loc,scale,zone,b):
 bpy.ops.mesh.primitive_uv_sphere_add(segments=20,ring_count=12,location=loc); o=bpy.context.object; o.scale=scale
 return finish(o,n,zone,b)
def cyl(n,loc,r,depth,zone,b):
 bpy.ops.mesh.primitive_cylinder_add(vertices=24,radius=r,depth=depth,location=loc,rotation=(math.pi/2,0,0)); return finish(bpy.context.object,n,zone,b)
def ear(x):
 verts=[(x-.19,-.08,.92),(x+.19,-.08,.92),(x+(.12 if x>0 else -.12),-.04,1.49),(x-.19,.18,.92),(x+.19,.18,.92),(x+(.12 if x>0 else -.12),.13,1.49)]
 mesh=bpy.data.meshes.new('Ear'); mesh.from_pydata(verts,[],[(0,2,1),(3,4,5),(0,3,5,2),(1,2,5,4),(0,1,4,3)]); mesh.update(); o=bpy.data.objects.new('Cat ear',mesh); bpy.context.collection.objects.link(o); finish(o,'Cat ear','primary','head')
# body
box('Core',(0,0,.12),(1.0,.68,.75),'secondary','torso',.13)
box('Breast plate',(0,-.37,.19),(.55,.18,.56),'primary','torso',.08)
for s in [-1,1]:
 box('Chest side',(s*.39,-.34,.16),(.25,.18,.46),'primary','torso',.05)
 box('Chest vent',(s*.39,-.45,.14),(.13,.025,.24),'accent','torso',.01)
box('Waist',(0,0,-.35),(.8,.56,.30),'secondary','root',.07)
box('Belt',(0,-.32,-.36),(.28,.16,.28),'accent','root',.04)
sphere('Helmet',(0,0,.83),(.57,.43,.48),'primary','head')
box('Visor surround',(0,-.40,.77),(.85,.12,.25),'accent','head',.07)
box('Visor',(0,-.475,.78),(.70,.035,.13),'glow','head',.04)
box('Chin',(0,-.37,.59),(.28,.20,.16),'primary','head',.035)
box('Crown',(0,-.12,1.25),(.24,.55,.12),'secondary','head',.035)
for s in [-1,1]:
 ear(s*.37); sphere('Ear housing',(s*.54,0,.78),(.16,.26,.22),'secondary','head')
 side='arm.L' if s>0 else 'arm.R'; leg='leg.L' if s>0 else 'leg.R'
 sphere('Shoulder joint',(s*.65,0,.39),(.22,.24,.24),'accent',side)
 box('Shoulder armor',(s*.74,0,.46),(.50,.65,.25),'primary',side,.07,rot=(0,s*.12,s*-.12))
 if variant=='slab':
  box('Layered pauldron',(s*.77,.01,.31),(.53,.65,.15),'secondary',side,.045)
  box('Lower pauldron',(s*.78,.03,.22),(.45,.58,.12),'primary',side,.04)
 box('Upper arm',(s*.77,0,.04),(.28,.35,.39),'secondary',side,.06)
 box('Gauntlet',(s*.82,-.03,-.28),(.43,.48,.41),'primary',side,.075)
 box('Gauntlet panel',(s*.82,-.285,-.25),(.24,.04,.20),'accent',side,.025)
 sphere('Fist',(s*.82,-.02,-.52),(.20,.21,.18),'secondary',side)
 box('Hip plate',(s*.37,-.26,-.48),(.36,.23,.35),'primary','root',.055)
 box('Thigh',(s*.36,0,-.66),(.39,.45,.40),'secondary',leg,.065)
 box('Knee',(s*.36,-.27,-.80),(.35,.18,.25),'primary',leg,.05)
 box('Shin',(s*.37,0,-1.06),(.47,.50,.45),'primary',leg,.08)
 box('Shin vent',(s*.37,-.26,-1.05),(.22,.035,.17),'accent',leg,.02)
 box('Foot',(s*.37,-.12,-1.36),(.54,.75,.27),'secondary',leg,.06)
 box('Toe armor',(s*.37,-.30,-1.32),(.48,.37,.18),'primary',leg,.04)
# rear package: front is Blender -Y; rear nozzles point +Y
box('Backpack',(0,.43,.23),(.72,.35,.55),'secondary','torso',.075)
box('Backpack top',(0,.62,.40),(.58,.06,.18),'primary','torso',.025)
for s in [-1,1]:
 cyl('Thruster rim',(s*.19,.66,.08),.15,.16,'accent','torso')
 cyl('Thruster light',(s*.19,.755,.08),.105,.035,'glow','torso')
if variant=='slab':
 box('Shield mount',(-1.0,.02,-.25),(.30,.42,.55),'secondary','arm.R',.05)
 box('Slab shield',(-1.08,-.35,-.31),(.58,.22,1.65),'primary','arm.R',.07)
 box('Shield exterior',(-1.08,-.48,-.30),(.43,.06,1.30),'secondary','arm.R',.025)
 for z in [-.75,.25]: box('Shield inset',(-1.08,-.52,z),(.31,.025,.18),'accent','arm.R',.01)
# animations as NLA tracks, one independently named clip each
poses={'idle':(.025,.025,.015),'fly':(.18,-.14,.08),'dash':(.32,-.3,.14),'fire':(-.08,.45,-.05),'hit':(-.22,-.18,.12),'down':(-.65,.35,.55)}
for name,(torso,arm,leg) in poses.items():
 action=bpy.data.actions.new(name); rig.animation_data_create(); rig.animation_data.action=action
 for frame,factor in [(1,0 if name not in ('fly',) else .6),(12,1),(24,0 if name in ('idle','hit','fire') else 1)]:
  for bn,val in [('torso',torso),('arm.L',arm),('arm.R',arm),('leg.L',leg),('leg.R',-leg*.6)]:
   p=rig.pose.bones[bn]; p.rotation_mode='XYZ'; p.rotation_euler=(val*factor,0,0); p.keyframe_insert(data_path='rotation_euler',frame=frame,group=bn)
 track=rig.animation_data.nla_tracks.new(); track.name=name; track.strips.new(name,1,action); rig.animation_data.action=None
for p in rig.pose.bones: p.rotation_euler=(0,0,0)
# Export only rig and its weighted meshes.
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(out,'mech_'+variant+'.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out,'mech_'+variant+'.blend'))
# Transparent stills: cameras are not part of the glTF.
scene=bpy.context.scene; scene.render.engine='CYCLES'; scene.cycles.samples=16; scene.render.film_transparent=True; scene.render.resolution_x=640; scene.render.resolution_y=640; scene.render.resolution_percentage=100
scene.world.color=(.25,.25,.25)
def point(obj,target): obj.rotation_euler=(Vector(target)-obj.location).to_track_quat('-Z','Y').to_euler()
for loc,power,size in [((4,-6,7),900,5),((-5,1,4),700,4),((0,5,5),600,3)]:
 data=bpy.data.lights.new('softbox','AREA'); data.energy=power; data.shape='DISK'; data.size=size; ob=bpy.data.objects.new('softbox',data); bpy.context.collection.objects.link(ob); ob.location=loc; point(ob,(0,0,0))
data=bpy.data.cameras.new('Preview'); cam=bpy.data.objects.new('Preview',data); bpy.context.collection.objects.link(cam); scene.camera=cam; data.type='ORTHO'; data.ortho_scale=4.4
for name,loc in [('front',(0,-8,1)),('side',(8,0,1)),('back',(0,8,1)),('threequarter',(6,-8,3)),('chase',(0,28,6))]:
 cam.location=loc; point(cam,(0,0,0)); data.type='PERSP' if name=='chase' else 'ORTHO'; data.lens=50
 scene.render.filepath=os.path.join(out,variant+'-'+name+'-v1.png'); bpy.ops.render.render(write_still=True)
