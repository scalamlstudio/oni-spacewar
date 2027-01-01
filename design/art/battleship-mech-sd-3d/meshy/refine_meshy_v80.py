import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v79.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
scene=bpy.context.scene;scene.frame_set(1)
# These entire armour objects are rigid leg shells: every vertex follows its
# corresponding leg bone. Remove stray deformation weights on those objects.
for name,bone in [('Leg L','leg.L'),('Leg R','leg.R')]:
 o=bpy.data.objects[name];ids=list(range(len(o.data.vertices)))
 for g in o.vertex_groups:
  if g.name in rig.data.bones:
   try:g.remove(ids)
   except RuntimeError:pass
 o.vertex_groups[bone].add(ids,1.0,'REPLACE')
 bm=bmesh.new();bm.from_mesh(o.data);print(name,'vertices',len(ids),'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert all(e.is_manifold for e in bm.edges);bm.free()
 assert all(abs(o.vertex_groups[bone].weight(i)-1)<1e-6 for i in ids)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v80.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v80.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v80-'+n+'.png');bpy.ops.render.render(write_still=True)

# Inspect animated connections in the two largest movements.
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=True
for t in rig.animation_data.nla_tracks:
 if t.name in ('hit','down'):
  t.mute=False;scene.frame_set(12)
  for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
   cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-pose-v80-'+t.name+'-'+n+'.png');bpy.ops.render.render(write_still=True)
  t.mute=True
