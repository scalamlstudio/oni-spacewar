import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v29.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
body=bpy.data.objects['mesh_node']
# Reshape the existing front chest into a shallow tapered plane. The
# displacement fades at the edge so the surface stays joined to the shell.
for v in body.data.vertices:
 q=body.matrix_world@v.co; x=abs(q.x)
 if x<.23 and -.02<q.z<.40 and q.y<-.70:
  target=-.84-.25*q.z+.08*x
  w=min(1.,(.23-x)/.07,(q.z+.02)/.07,(.40-q.z)/.07)
  q.y+=max(-.045,min(.045,(target-q.y)*.75))*max(0.,w)
  v.co=body.matrix_world.inverted()@q
# Shape a broad shin patch on each side using the same tapered plane.
for v in body.data.vertices:
 q=body.matrix_world@v.co; x=abs(q.x)
 if .28<x<.61 and -1.24<q.z<-.96 and q.y<-.46:
  target=-.78117+.25714*x-.11538*q.z
  w=min(1.,(x-.28)/.05,(.61-x)/.05,(q.z+1.24)/.05,(-.96-q.z)/.05)
  if abs(target-q.y)<.08:
   q.y+=max(-.025,min(.025,(target-q.y)*.6))*max(0.,w)
   v.co=body.matrix_world.inverted()@q
# Ease the outer upper-arm skin toward its gauntlet bone at the cut seam.
names=("root","torso","head","arm.L","arm.R","leg.L","leg.R")
for v in body.data.vertices:
 q=body.matrix_world@v.co
 if abs(q.x)>.70 and .055<q.z<.22:
  blend=max(0.,min(1.,(.22-q.z)/.165))*max(0.,min(1.,(abs(q.x)-.70)/.08))
  if not blend: continue
  weights={body.vertex_groups[g.group].name:g.weight for g in v.groups if body.vertex_groups[g.group].name in names}
  target="arm.L" if q.x>0 else "arm.R"
  for name in names:
   val=weights.get(name,0.)*(1-blend)+(blend if name==target else 0.)
   if val>0: body.vertex_groups[name].add([v.index],val,"REPLACE")
   elif name in weights: body.vertex_groups[name].remove([v.index])
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v30.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v30.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v30-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v30-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v30-'+t.name+'-'+n,loc)
 t.mute=True
