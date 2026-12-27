import bpy, math, os
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
for datablocks in (bpy.data.materials, bpy.data.armatures, bpy.data.actions):
    pass

def material(name, value, emission=False):
    m = bpy.data.materials.new(name); m.diffuse_color = (value, value, value, 1)
    m.use_nodes = True
    p = m.node_tree.nodes.get('Principled BSDF')
    p.inputs['Base Color'].default_value = (value, value, value, 1)
    p.inputs['Roughness'].default_value = .75
    if emission:
        p.inputs['Emission Color'].default_value = (value, value, value, 1)
        p.inputs['Emission Strength'].default_value = 4.0
    return m
primary = material('primary', .52); secondary = material('secondary', .12)
accent = material('accent', .28); glow = material('glow', .9, True)
exhaust = material('exhaust', .5, True)
exhaust.node_tree.nodes.get('Principled BSDF').inputs['Emission Color'].default_value = (.03, .48, 1.0, 1)
exhaust.node_tree.nodes.get('Principled BSDF').inputs['Emission Strength'].default_value = 2.0

# An armature with rigidly weighted components keeps every part editable.
armdata = bpy.data.armatures.new('MechRig'); rig = bpy.data.objects.new('MechRig', armdata)
bpy.context.collection.objects.link(rig); bpy.context.view_layer.objects.active = rig
rig.select_set(True); bpy.ops.object.mode_set(mode='EDIT')
def bone(name, head, tail, parent=None):
    b = armdata.edit_bones.new(name); b.head=head; b.tail=tail
    if parent: b.parent=armdata.edit_bones[parent]
bone('root',(0,0,.9),(0,0,1.2))
bone('body',(0,0,1.15),(0,0,2.05),'root')
for s in (-1,1):
    label = 'L' if s < 0 else 'R'
    bone('leg.'+label,(s*.48,0,1.0),(s*.48,0,.52),'root')
    bone('arm.'+label,(s*1.15,0,1.95),(s*1.35,0,1.3),'body')
bpy.ops.object.mode_set(mode='OBJECT'); rig.select_set(False)

variants={'rounded':[], 'layered':[], 'shield':[]}; meshes=[]
def part(name, loc, scale, mat, group='body', bevel=.12, variant=None, kind='cube', rot=None):
    if kind == 'sphere': bpy.ops.mesh.primitive_uv_sphere_add(segments=16, ring_count=8, location=loc)
    else: bpy.ops.mesh.primitive_cube_add(size=1, location=loc)
    o=bpy.context.object; o.name=name; o.dimensions=scale
    if rot: o.rotation_euler=rot
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if kind=='cube' and bevel:
        mod=o.modifiers.new('Soft bevel','BEVEL'); mod.width=bevel; mod.segments=2
        bpy.context.view_layer.objects.active=o; bpy.ops.object.modifier_apply(modifier=mod.name)
    o.data.materials.append(mat)
    vg=o.vertex_groups.new(name=group); vg.add(list(range(len(o.data.vertices))),1,'REPLACE')
    mod=o.modifiers.new('Rig','ARMATURE'); mod.object=rig
    o.parent=rig
    meshes.append(o)
    if variant: variants[variant].append(o)
    return o

# Front is -Y. Components overlap as real armor plates, not painted patches.
part('Core',(0,0,1.63),(1.7,1.05,1.35),secondary,bevel=.22)
part('Chest',(0,-.48,1.86),(1.75,.38,.65),primary,bevel=.15)
part('Breastplate',(0,-.66,1.83),(1.2,.18,.40),primary,bevel=.1)
part('Belly',(0,-.48,1.35),(1.45,.4,.40),accent,bevel=.12)
part('Belly light',(0,-.71,1.35),(.36,.08,.1),glow,bevel=.03)
part('Pelvis',(0,0,1.02),(1.52,.95,.46),accent,group='root',bevel=.14)
part('Head',(0,-.12,2.25),(.62,.65,.42),primary,bevel=.11)
part('Visor',(0,-.48,2.25),(.5,.10,.13),secondary,bevel=.04)
for s in (-1,1):
    lab='L' if s<0 else 'R'
    part('Eye '+lab,(s*.13,-.542,2.26),(.13,.035,.06),glow,bevel=.015)
    # Pointed ears, clearly distinct from antennas.
    bpy.ops.mesh.primitive_cone_add(vertices=4, radius1=.16, radius2=.012, depth=.32, location=(s*.25,-.1,2.52), rotation=(0,0,math.pi/4))
    ear=bpy.context.object; ear.name='Cat ear '+lab; ear.data.materials.append(primary)
    vg=ear.vertex_groups.new(name='body'); vg.add(list(range(len(ear.data.vertices))),1,'REPLACE')
    m=ear.modifiers.new('Rig','ARMATURE'); m.object=rig; meshes.append(ear)
    ear.parent=rig
    part('Back pack '+lab,(s*.53,.49,2.02),(.52,.48,.72),accent,bevel=.13)
    # Dark nozzle lip and a tapered, rearward exhaust volume give direction.
    part('Nozzle '+lab,(s*.53,.79,2.02),(.42,.18,.48),secondary,bevel=.07)
    bpy.ops.mesh.primitive_cone_add(vertices=12, radius1=.22, radius2=.055, depth=.72, location=(s*.53,1.23,2.02), rotation=(-math.pi/2,0,0))
    plume=bpy.context.object; plume.name='Exhaust '+lab; plume.data.materials.append(exhaust)
    vg=plume.vertex_groups.new(name='body'); vg.add(list(range(len(plume.data.vertices))),1,'REPLACE')
    mod=plume.modifiers.new('Rig','ARMATURE'); mod.object=rig; plume.parent=rig; meshes.append(plume)
    part('Hip '+lab,(s*.55,0,.93),(.58,.75,.47),secondary,group='leg.'+lab,bevel=.13)
    part('Shin '+lab,(s*.55,-.02,.55),(.64,.77,.66),primary,group='leg.'+lab,bevel=.14)
    part('Knee '+lab,(s*.55,-.43,.68),(.53,.16,.27),accent,group='leg.'+lab,bevel=.07)
    part('Foot '+lab,(s*.55,-.22,.22),(.77,1.02,.36),accent,group='leg.'+lab,bevel=.12)
    part('Toe '+lab,(s*.55,-.67,.25),(.49,.12,.13),glow,group='leg.'+lab,bevel=.03)
    part('Upper arm '+lab,(s*1.25,0,1.55),(.52,.69,.75),secondary,group='arm.'+lab,bevel=.13)
    part('Forearm '+lab,(s*1.4,-.03,1.14),(.62,.76,.68),primary,group='arm.'+lab,bevel=.15)
    part('Fist '+lab,(s*1.4,-.10,.83),(.52,.60,.38),accent,group='arm.'+lab,bevel=.1)
    part('Rounded shoulder '+lab,(s*1.12,0,2.05),(.85,.99,.78),primary,'body',variant='rounded',kind='sphere')
    part('Rounded cap '+lab,(s*1.37,-.45,2.02),(.40,.15,.28),accent,'body',variant='rounded',bevel=.06)
    for j in range(3):
        part('Layer %d '%j+lab,(s*(1.15+.09*j),0,2.24-.19*j),(.96+.08*j,1.02,.22), primary if j!=1 else accent,'body',variant='layered',bevel=.07)
    part('Shield shoulder '+lab,(s*1.17,-.05,2.03),(.86,.92,.78),accent,'body',variant='shield',bevel=.13)
    part('Shield face '+lab,(s*1.17,-.53,2.03),(.67,.13,.56),primary,'body',variant='shield',bevel=.09)

scene=bpy.context.scene
scene.render.engine='CYCLES'; scene.cycles.samples=12
scene.cycles.use_denoising=True
scene.render.image_settings.file_format='PNG'; scene.render.image_settings.color_mode='RGBA'
scene.render.film_transparent=True; scene.render.resolution_x=320; scene.render.resolution_y=320; scene.render.resolution_percentage=100
scene.world.color=(.19,.19,.19)
scene.view_settings.view_transform='Standard'
def light(name, loc, power, size):
    data=bpy.data.lights.new(name,'AREA'); data.energy=power; data.shape='DISK'; data.size=size
    o=bpy.data.objects.new(name,data); bpy.context.collection.objects.link(o); o.location=loc; o.rotation_euler=(Vector((0,0,1.25))-o.location).to_track_quat('-Z','Y').to_euler()
light('Key', (4,-6,8), 700, 5); light('Fill',(-5,-2,4),350,4); light('Rim',(0,5,6),500,3)
camdata=bpy.data.cameras.new('Camera'); cam=bpy.data.objects.new('Camera',camdata); bpy.context.collection.objects.link(cam)
camdata.type='ORTHO'; camdata.ortho_scale=4.25; scene.camera=cam
def camera(angle):
    a=math.radians(angle); cam.location=(6*math.sin(a),-6*math.cos(a),4.5)
    cam.rotation_euler=(Vector((0,0,1.27))-cam.location).to_track_quat('-Z','Y').to_euler()
def show_variant(name):
    for v,objects in variants.items():
        for o in objects: o.hide_render=(v!=name); o.hide_set(v!=name)
show_variant('rounded'); camera(0)

# Named actions and NLA tracks are exported as separate clips.
def pose(frame, l, r, bodydrop, lean=0, lift_l=0, lift_r=0):
    for name,angle in [('leg.L',l),('leg.R',r),('arm.L',-l*.5),('arm.R',-r*.5)]:
        p=rig.pose.bones[name]; p.rotation_mode='XYZ'; p.rotation_euler=(math.radians(angle),0,0); p.keyframe_insert(data_path='rotation_euler',frame=frame)
    for name,lift in [('leg.L',lift_l),('leg.R',lift_r)]:
        p=rig.pose.bones[name]; p.location=(0,-lift,0); p.keyframe_insert(data_path='location',frame=frame)
    p=rig.pose.bones['root']; p.location=(0,bodydrop,0); p.rotation_mode='XYZ'; p.rotation_euler=(0,math.radians(lean),0)
    p.keyframe_insert(data_path='location',frame=frame); p.keyframe_insert(data_path='rotation_euler',frame=frame)
rig.animation_data_create()
pose(1,0,0,0); pose(24,0,0,0)
idle=rig.animation_data.action; idle.name='idle'; rig.animation_data.action=None
track=rig.animation_data.nla_tracks.new(); track.name='idle'; track.strips.new('idle',1,idle)
for f,l,r,z,lean,ll,lr in [(1,20,-20,-.08,-3,0,0),(7,6,-6,.03,2,.14,0),(13,-20,20,-.08,3,0,0),(19,-6,6,.03,-2,0,.14),(25,20,-20,-.08,-3,0,0)]: pose(f,l,r,z,lean,ll,lr)
walk=rig.animation_data.action; walk.name='walk'; rig.animation_data.action=None
track=rig.animation_data.nla_tracks.new(); track.name='walk'; track.strips.new('walk',1,walk)
# Battle actions are separate exploratory poses, with readable anticipation and recovery.
def battle_clip(name, keys):
    for f,l,r,z,lean,ll,lr in keys:
        pose(f,l,r,z,lean,ll,lr)
        # Exaggerated upper-body action reads from the chase view.
        if name in ('fire', 'hit'):
            amount = (1 if f == 4 else 0)
            for side, angle in ([('arm.L', -65), ('arm.R', -65)] if name == 'fire' else [('arm.L', 55), ('arm.R', -55)]):
                pb = rig.pose.bones[side]; pb.rotation_euler.x = math.radians(angle * amount); pb.keyframe_insert(data_path='rotation_euler', frame=f)
    action=rig.animation_data.action; action.name=name; rig.animation_data.action=None
    track=rig.animation_data.nla_tracks.new(); track.name=name; track.strips.new(name,1,action)
battle_clip('fly', [(1,8,-8,0,0,0,0),(13,12,-12,.04,2,0,0),(25,8,-8,0,0,0,0)])
battle_clip('dash', [(1,8,-8,0,0,0,0),(5,-22,-22,-.06,12,0,0),(14,-16,-16,0,8,0,0),(20,8,-8,0,0,0,0)])
battle_clip('fire', [(1,8,-8,0,0,0,0),(4,22,-5,-.04,-5,0,0),(12,8,-8,0,0,0,0)])
battle_clip('hit', [(1,8,-8,0,0,0,0),(4,-12,18,-.08,-12,0,0),(14,8,-8,0,0,0,0)])
battle_clip('down', [(1,8,-8,0,0,0,0),(20,35,20,-.18,24,0,0)])
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_start=1; scene.frame_end=25
rig.animation_data.action=idle; scene.frame_set(1)
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE,'mech.blend'))

# Centre the battle model on its hit sphere. The Blender source remains feet-based
# for the existing sprite renders; the exported scene root supplies the offset.
rig.location.z = -1.36
# Export a ready-to-view file for each shoulder option on the same rig.
rig.animation_data.action=None
for t in rig.animation_data.nla_tracks: t.mute=False
for variant,filename in [('rounded','mech.glb'),('layered','mech-layered.glb'),('shield','mech-shield.glb')]:
    show_variant(variant)
    bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
    for o in meshes:
        if not any(o in variants[v] for v in variants if v != variant): o.select_set(True)
    bpy.context.view_layer.objects.active=rig
    bpy.ops.export_scene.gltf(filepath=os.path.join(HERE,filename), export_format='GLB', use_selection=True, export_animations=True, export_animation_mode='NLA_TRACKS')
show_variant('rounded')
rig.location.z = 0  # restore the original framing for the transparent test render
for t in rig.animation_data.nla_tracks: t.mute=True
rig.animation_data.action=idle; scene.frame_set(1)
scene.render.filepath=os.path.join(HERE,'test-v1.png'); bpy.ops.render.render(write_still=True)
