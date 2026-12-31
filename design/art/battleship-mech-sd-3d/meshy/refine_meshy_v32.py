import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v31.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
body=bpy.data.objects['mesh_node']
# Flatten bounded front regions in place to form broad armour faces.
def fade(v,lo,hi,edge): return max(0.,min(1.,(v-lo)/edge,(hi-v)/edge))
for name in ("Left gauntlet","Right gauntlet"):
 o=bpy.data.objects[name]; inv=o.matrix_world.inverted(); changed=0
 for v in o.data.vertices:
  q=o.matrix_world@v.co; x=abs(q.x)
  if .64<x<1.09 and -.57<q.z<-.10 and q.y<-.49:
   w=fade(x,.64,1.09,.09)*fade(q.z,-.57,-.10,.09)
   d=max(-.075,min(.075,-.61-q.y)); q.y+=d*w*.8; v.co=inv@q
   if w>0: changed+=1
 print("FLATTEN_GAUNTLET",name,changed)
inv=body.matrix_world.inverted(); changed=0
for v in body.data.vertices:
 q=body.matrix_world@v.co; x=abs(q.x)
 if .26<x<.67 and -1.27<q.z<-.91 and q.y<-.48:
  w=fade(x,.26,.67,.08)*fade(q.z,-1.27,-.91,.08)
  target=-.71-.10*q.z; d=max(-.06,min(.06,target-q.y))
  q.y+=d*w*.8; v.co=inv@q
  if w>0: changed+=1
print("FLATTEN_SHINS",changed)
# Match skirt boundary weights to the nearest leg boundary, fading through
# a short transition instead of forcing the whole armour panel to bend.
from mathutils import kdtree
legverts=[body.matrix_world@v.co for v in body.data.vertices if (body.matrix_world@v.co).z<-.715]
kd=kdtree.KDTree(len(legverts))
for i,q in enumerate(legverts): kd.insert(q,i)
kd.balance()
skirt=bpy.data.objects["Full hip skirt"]; root=skirt.vertex_groups["root"]; left=skirt.vertex_groups["leg.L"]; right=skirt.vertex_groups["leg.R"]; changed=0
for v in skirt.data.vertices:
 q=skirt.matrix_world@v.co
 if q.z<-.59 and abs(q.x)>.15:
  _,_,dist=kd.find(q); blend=max(0.,min(1.,(.12-dist)/.09))*max(0.,min(1.,(-q.z-.59)/.08))
  if blend>0:
   side=left if q.x>0 else right
   try: prior=side.weight(v.index)
   except RuntimeError: prior=0.
   t=prior+(1-prior)*blend; root.add([v.index],1-t,"REPLACE"); side.add([v.index],t,"REPLACE"); changed+=1
print("HIP_BOUNDARY_VERTICES",changed)
# Average the mirrored skirt weights, including centre-line leg weights, and
# normalize them so both halves deform consistently.
sk=skirt.data.vertices; skd=kdtree.KDTree(len(sk))
for v in sk: skd.insert(v.co,v.index)
skd.balance()
def getweight(group,index):
 try: return group.weight(index)
 except RuntimeError: return 0.
for v in sk:
 _,j,d=skd.find(Vector((-v.co.x,v.co.y,v.co.z)))
 if d>.005 or j<v.index: continue
 a=v.index; r=(getweight(root,a)+getweight(root,j))*.5
 l=(getweight(left,a)+getweight(right,j))*.5
 rr=(getweight(right,a)+getweight(left,j))*.5
 total=r+l+rr
 if total<=0: continue
 r/=total; l/=total; rr/=total
 for idx,lw,rw in ((a,l,rr),(j,rr,l)):
  for group,value in ((root,r),(left,lw),(right,rw)):
   if value>0: group.add([idx],value,'REPLACE')
   else: group.remove([idx])
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v32.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v32.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v32-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v32-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v32-'+t.name+'-'+n,loc)
 t.mute=True
