import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v30.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
body=bpy.data.objects['mesh_node']
# Build a low, tapered plate profile directly into the connected shell.
# The displaced region fades at its edges so it retains its neighboring faces.
def falloff(v,lo,hi,edge):
 return max(0.,min(1.,(v-lo)/edge,(hi-v)/edge))
for v in body.data.vertices:
 q=body.matrix_world@v.co; x=abs(q.x)
 if q.y<-.70 and x<.24 and -.03<q.z<.40:
  w=falloff(x,0,.24,.055)*falloff(q.z,-.03,.40,.07)
  # The middle seam is a continuous part of the plate.
  if x<.055: w=falloff(q.z,-.03,.40,.07)
  q.y-=.028*w; v.co=body.matrix_world.inverted()@q
 elif q.y<-.48 and .28<x<.61 and -1.25<q.z<-.90:
  w=falloff(x,.28,.61,.07)*falloff(q.z,-1.25,-.90,.07)
  q.y-=.025*w; v.co=body.matrix_world.inverted()@q
# Strengthen the skinned seam where the skirt meets each lower leg,
# while retaining a blend over the upper section of the skirt.
skirt=bpy.data.objects["Full hip skirt"]; root=skirt.vertex_groups["root"]; left=skirt.vertex_groups["leg.L"]; right=skirt.vertex_groups["leg.R"]
for v in skirt.data.vertices:
 q=skirt.matrix_world@v.co
 t=.72*max(0.,min(1.,(-q.z-.48)/.24))*max(0.,min(1.,(abs(q.x)-.08)/.12))
 root.add([v.index],1.-t,"REPLACE"); (left if q.x>=0 else right).add([v.index],t,"REPLACE")
# Darken the existing recessed chest side faces, retaining the main neutral
# grey centre and avoiding detached overlay geometry.
for f in body.data.polygons:
 q=body.matrix_world@(sum((body.data.vertices[i].co for i in f.vertices),Vector())/len(f.vertices))
 if .18<abs(q.x)<.36 and .11<q.z<.34 and q.y<-.67:
  f.material_index=body.data.materials.find('secondary')
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v31.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v31.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v31-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v31-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v31-'+t.name+'-'+n,loc)
 t.mute=True
