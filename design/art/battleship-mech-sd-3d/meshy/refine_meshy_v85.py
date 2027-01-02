import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v84.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1)
left=bpy.data.objects['Leg L']; right=bpy.data.objects['Leg R']
# Cut a shallow horizontal recess in the forward face of the connected shell.
bpy.ops.mesh.primitive_cube_add(size=1,location=(.49,-.88,-1.425))
tool=bpy.context.object;tool.name='temporary toe recess cutter';tool.dimensions=(.27,.30,.075)
bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
bpy.ops.object.select_all(action='DESELECT');left.select_set(True);bpy.context.view_layer.objects.active=left
m=left.modifiers.new('Toe panel recess','BOOLEAN');m.operation='DIFFERENCE';m.solver='FLOAT';m.object=tool
while left.modifiers.find(m.name)>0:bpy.ops.object.modifier_move_up(modifier=m.name)
bpy.ops.object.modifier_apply(modifier=m.name);bpy.data.objects.remove(tool,do_unlink=True)
bm=bmesh.new();bm.from_mesh(left.data);print('TOE',len(bm.verts),len(bm.faces),'volume',bm.calc_volume(signed=True),'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert len(bm.faces)>400 and bm.calc_volume(signed=True)>.2 and all(e.is_manifold for e in bm.edges);bm.free()
# Restore rigid leg skinning for new Boolean vertices.
for g in left.vertex_groups:
 if g.name in rig.data.bones:
  try:g.remove(list(range(len(left.data.vertices))))
  except RuntimeError:pass
left.vertex_groups['leg.L'].add(list(range(len(left.data.vertices))),1,'REPLACE')
right.data=left.data.copy()
for v in right.data.vertices:v.co.x=-v.co.x
for f in right.data.polygons:f.flip()
ids=list(range(len(right.data.vertices)))
for g in right.vertex_groups:
 if g.name in rig.data.bones:
  try:g.remove(ids)
  except RuntimeError:pass
right.vertex_groups['leg.R'].add(ids,1,'REPLACE');right.data.update()
for o in (left,right):
 bm=bmesh.new();bm.from_mesh(o.data);assert all(e.is_manifold for e in bm.edges);bm.free()
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v85.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v85.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v85-'+n+'.png');bpy.ops.render.render(write_still=True)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=True
for t in rig.animation_data.nla_tracks:
 t.mute=False;scene.frame_set(12)
 cam.location=(-6,-8,1.2);cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-clip-v85-'+t.name+'.png');bpy.ops.render.render(write_still=True);t.mute=True
