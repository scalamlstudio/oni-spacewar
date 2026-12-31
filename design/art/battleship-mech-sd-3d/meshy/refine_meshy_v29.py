import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v28.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
# Extend the upper ends of the capped joint sleeves toward the adjacent shells.
for o in rig.children:
 if o.name.startswith(("Hip sleeve","Elbow sleeve")):
  for v in o.data.vertices:
   if v.co.z>0: v.co.z+=.035
import numpy as np
# Fit small front-facing regions to planes and blend toward the boundaries.
# Symmetric coordinates are used for both halves; deformation is capped at 3cm.
def patch(objnames,region):
 xmin,xmax,zmin,zmax,ymax=region
 objs=[bpy.data.objects[n] for n in objnames]
 sample=[]
 for v in objs[0].data.vertices:
  q=objs[0].matrix_world@v.co
  if xmin<q.x<xmax and zmin<q.z<zmax and q.y<ymax: sample.append((q.x,q.z,q.y))
 if len(sample)<8: print("PLANE_SKIPPED",objnames,len(sample)); return
 m=np.array([[1,x,z] for x,z,y in sample]); yy=np.array([y for x,z,y in sample]); coeff=np.linalg.lstsq(m,yy,rcond=None)[0]
 print("PLANE",objnames,len(sample),coeff)
 for o in objs:
  inv=o.matrix_world.inverted()
  for v in o.data.vertices:
   q=o.matrix_world@v.co; x=abs(q.x)
   if not (xmin<x<xmax and zmin<q.z<zmax and q.y<ymax): continue
   target=coeff[0]+coeff[1]*x+coeff[2]*q.z; dist=target-q.y
   if abs(dist)>.08: continue
   w=min(1.,(x-xmin)/.04,(xmax-x)/.04,(q.z-zmin)/.04,(zmax-q.z)/.04)
   q.y+=max(-.03,min(.03,dist*.7))*max(0.,w); v.co=inv@q
patch(["Left gauntlet","Right gauntlet"],(.74,1.07,-.45,-.16,-.50))
# Shape the sparse central chest as a shallow sloped plate in-place.
body=bpy.data.objects["mesh_node"]
for v in body.data.vertices:
 q=body.matrix_world@v.co; x=abs(q.x)
 if x<.17 and -.02<q.z<.40 and q.y<-.76:
  target=-.83-.29*q.z
  w=min(1.,(.17-x)/.06,(q.z+.02)/.06,(.40-q.z)/.06)
  q.y+=max(-.03,min(.03,(target-q.y)*.6))*max(0.,w)
  v.co=body.matrix_world.inverted()@q
patch(["mesh_node"],(.28,.61,-1.24,-.96,-.46))
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v29.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v29.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v29-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v29-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v29-'+t.name+'-'+n,loc)
 t.mute=True
