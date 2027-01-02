import bpy,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v89.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1)
# A compact inner neck overlaps the helmet and torso and follows the torso.
bpy.ops.mesh.primitive_uv_sphere_add(segments=16,ring_count=8,location=(0,-.27,.56))
o=bpy.context.object;o.name='Neck inner joint';o.scale=(.23,.23,.16)
bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)
o.data.materials.append(bpy.data.materials['secondary']);o.parent=rig
mod=o.modifiers.new('Rig','ARMATURE');mod.object=rig
o.vertex_groups.new(name='torso').add(list(range(len(o.data.vertices))),1,'REPLACE')
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for ob in bpy.context.scene.objects:
 if ob==rig or ob.parent==rig or ob.parent==mount:ob.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v90.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v90.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v90-'+n+'.png');bpy.ops.render.render(write_still=True)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=True
for t in rig.animation_data.nla_tracks:
 if t.name not in ('hit','down'):continue
 t.mute=False
 for frame in (6,18):
  scene.frame_set(frame)
  for n,loc in [('front',(0,-8,.15)),('side',(8,0,.15))]:
   cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-v90-'+t.name+'-'+str(frame)+'-'+n+'.png');bpy.ops.render.render(write_still=True)
 t.mute=True
