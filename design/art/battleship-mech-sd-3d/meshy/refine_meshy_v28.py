import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v27.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
# Close the previously omitted lower caps: the joints stay watertight even
# when animation reveals an end, removing dependence on shell overlap.
import bmesh, numpy as np
for o in rig.children:
 if o.name.startswith(("Hip sleeve","Elbow sleeve")):
  bm=bmesh.new(); bm.from_mesh(o.data)
  rim=[e for e in bm.edges if e.is_boundary]
  if rim: bmesh.ops.holes_fill(bm,edges=rim,sides=0)
  bm.to_mesh(o.data); bm.free(); o.data.update()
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
patch(["mesh_node"],(.015,.15,.07,.34,-.77))
patch(["mesh_node"],(.28,.61,-1.24,-.96,-.46))
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v28.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v28.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v28-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v28-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v28-'+t.name+'-'+n,loc)
 t.mute=True
