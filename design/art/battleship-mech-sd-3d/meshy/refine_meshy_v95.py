import bpy, os, bmesh
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v94.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1)
# Enlarge the whole helmet and visor consistently about the head joint.
pivot=rig.data.bones['head'].head_local.copy()
body=bpy.data.objects['mesh_node']; head=body.vertex_groups['head'].index
for v in body.data.vertices:
 if any(g.group==head and g.weight>.5 for g in v.groups):v.co=pivot+(v.co-pivot)*1.12
visor=bpy.data.objects['V visor draft']
for v in visor.data.vertices:v.co=pivot+(v.co-pivot)*1.12
# Relax the broad dome without melting the pointed ears or visor/brow edges.
bm=bmesh.new();bm.from_mesh(body.data);bm.verts.ensure_lookup_table()
head_ids={v.index for v in body.data.vertices if any(g.group==head and g.weight>.5 for g in v.groups)}
dome=[v for v in bm.verts if v.index in head_ids and v.co.z>1.12 and not (abs(v.co.x)>.30 and v.co.z>1.30)]
for _ in range(2):bmesh.ops.smooth_vert(bm,verts=dome,factor=.28,use_axis_x=True,use_axis_y=True,use_axis_z=True)
bm.to_mesh(body.data);bm.free();body.data.update();visor.data.update()
# Bring the pack forward into the armour and shorten its projection, preserving its mount.
pack=bpy.data.objects['backpack'];assert pack.parent.name=='backpack_mount'
for v in pack.data.vertices:v.co.y=v.co.y*.58-.025
pack.data.update()
# Rounded upper shell over each existing pauldron, rigged to the same rigid arm.
primary=next(m for m in body.data.materials if m and m.name=='primary')
for side,sign in [('L',1),('R',-1)]:
 bpy.ops.mesh.primitive_cube_add(size=1,location=(sign*.86,-.235,.67))
 ob=bpy.context.object;ob.name='Rounded shoulder upper '+side
 ob.scale=(.68,.56,.20);bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
 bevel=ob.modifiers.new('Rounded plate edges','BEVEL');bevel.width=.075;bevel.segments=3
 bpy.ops.object.modifier_apply(modifier=bevel.name)
 ob.rotation_euler.y=sign*.16
 for poly in ob.data.polygons:poly.use_smooth=True
 ob.data.materials.append(primary);ob.parent=rig
 g=ob.vertex_groups.new(name='arm.'+side);g.add(list(range(len(ob.data.vertices))),1.0,'REPLACE')
 mod=ob.modifiers.new('Armature','ARMATURE');mod.object=rig
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for ob in bpy.context.scene.objects:
 if ob==rig or ob.parent==rig or ob.parent==mount:ob.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v95.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v95.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v95-'+n+'.png');bpy.ops.render.render(write_still=True)
