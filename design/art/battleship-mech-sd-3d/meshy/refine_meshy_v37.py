import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v36.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks: t.mute=True
bpy.context.scene.frame_set(1); bpy.context.view_layer.update()
def smooth(a,b,x):
 t=max(0.,min(1.,(x-a)/(b-a))); return t*t*(3-2*t)
# Fit broad, symmetric front faces in the existing topology; fade at the outline.
def panel(o, kind):
 count=0
 for v in o.data.vertices:
  q=o.matrix_world@v.co; x=abs(q.x)
  if kind=='gauntlet':
   strength=smooth(.60,.74,x)*(1-smooth(1.02,1.15,x))*smooth(-.68,-.54,q.z)*(1-smooth(-.22,-.07,q.z))*smooth(.27,.48,-q.y)
   target=-.545
  else:
   strength=smooth(.18,.30,x)*(1-smooth(.56,.69,x))*smooth(-1.36,-1.22,q.z)*(1-smooth(-.91,-.75,q.z))*smooth(.22,.38,-q.y)
   target=-.42
  if strength>0:
   q.y += (target-q.y)*strength*.88; v.co=o.matrix_world.inverted()@q; count+=1
 o.data.update(); print('PANEL',o.name,kind,count)
left=bpy.data.objects['Left gauntlet']; right=bpy.data.objects['Right gauntlet']; body=bpy.data.objects['mesh_node']
panel(left,'gauntlet')
# Use mirrored coordinates while retaining each side's original vertex groups.
assert len(left.data.vertices)==len(right.data.vertices)
for lv,rv in zip(left.data.vertices,right.data.vertices): rv.co.x=-lv.co.x; rv.co.y=lv.co.y; rv.co.z=lv.co.z
right.data.update()
# Shin flattening trial was discarded after it distorted the mesh in preview.
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks: t.mute=False
bpy.ops.object.select_all(action='DESELECT')
mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v37.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v37.blend'))
scene=bpy.context.scene; cam=scene.camera
for t in rig.animation_data.nla_tracks: t.mute=True
rig.data.pose_position='REST'; scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,'meshy-draft-v37-'+n+'.png'); bpy.ops.render.render(write_still=True)
