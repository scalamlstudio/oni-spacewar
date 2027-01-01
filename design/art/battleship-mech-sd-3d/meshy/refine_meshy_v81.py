import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v80.blend'))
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
# Taper the sole toward the ankle without altering the grounded plane.
for name,sign in [('Leg L',1),('Leg R',-1)]:
 o=bpy.data.objects[name];changed=0
 for v in o.data.vertices:
  if v.co.z < -1.395:
   f=min(1.,max(0.,(-1.395-v.co.z)/.095));v.co.x=sign*(.49+(sign*v.co.x-.49)*(1.-.10*f));v.co.y=-.35+(v.co.y+.35)*(1.-.08*f);changed+=1
 o.data.update();print(name,'SOLE VERTICES',changed)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v81.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v81.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v81-'+n+'.png');bpy.ops.render.render(write_still=True)

# Sample every clip at its midpoint for visible gaps and deformation.
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=True
for t in rig.animation_data.nla_tracks:
 t.mute=False
 if t.strips:
  strip=t.strips[0];frame=int((strip.frame_start+strip.frame_end)/2);scene.frame_set(frame)
  cam.location=(-6,-8,1.2);cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-clip-v81-'+t.name+'.png');bpy.ops.render.render(write_still=True);print('CLIP',t.name,frame)
 t.mute=True
