import bpy,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v93.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1)
# Give the recessed toe panel a defined inner frame and reshape its outer corners.
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R']
secondary=next(i for i,m in enumerate(left.data.materials) if m and m.name=='secondary')
faces=0
for f in left.data.polygons:
 c=f.center
 if .37<c.x<.61 and -.77<c.y<-.74 and -1.47<c.z<-1.36 and f.normal.y<-.9:
  f.material_index=secondary;faces+=1
print('PANEL FACES',faces);assert faces>0
count=0
for v in left.data.vertices:
 x,y,z=v.co
 if .70<x<.82 and -.46<y<-.12 and -1.28<z<-1.04:
  v.co.x-=.006;count+=1
left.data.update();print('ANKLE VERTICES',count);assert count>0
right.data=left.data.copy()
for v in right.data.vertices:v.co.x=-v.co.x
for f in right.data.polygons:f.flip()
ids=list(range(len(right.data.vertices)))
for g in right.vertex_groups:
 if g.name in rig.data.bones:
  try:g.remove(ids)
  except RuntimeError:pass
right.vertex_groups['leg.R'].add(ids,1,'REPLACE');right.data.update()
import bmesh
for ob in (left,right):
 bm=bmesh.new();bm.from_mesh(ob.data);print(ob.name,'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert all(e.is_manifold for e in bm.edges);bm.free()
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for ob in bpy.context.scene.objects:
 if ob==rig or ob.parent==rig or ob.parent==mount:ob.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v94.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v94.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v94-'+n+'.png');bpy.ops.render.render(write_still=True)
# Find the frame of maximum single-bone angular displacement in each clip.
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=True
for t in rig.animation_data.nla_tracks:
 t.mute=False; samples=[]
 for frame in range(1,25):
  scene.frame_set(frame)
  score=max((b.matrix_basis.to_quaternion().angle for b in rig.pose.bones),default=0)
  samples.append((score,frame))
 score,frame=max(samples);print('MAX_BONE_ANGLE',t.name,frame,score)
 for n,loc in [('front',(0,-8,.15)),('side',(8,0,.15))]:
  scene.frame_set(frame);cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-v94-'+t.name+'-'+n+'.png');bpy.ops.render.render(write_still=True)
 t.mute=True
