import bpy, bmesh, math, os, numpy as np
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v37.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks: t.mute=True
bpy.context.scene.frame_set(1); bpy.context.view_layer.update()
body=bpy.data.objects['mesh_node']; bm=bmesh.new(); bm.from_mesh(body.data); bm.normal_update()
# Each shin's most substantial forward-facing patch is rebuilt in place.
# Keep its perimeter, material boundaries, existing joint data and silhouette.
for side in (-1,1):
 def allowed(v):
  q=body.matrix_world@v.co
  return .18 < side*q.x < .70 and -1.30<q.z<-.88 and q.y<-.27
 candidates={f for f in bm.faces if all(allowed(v) for v in f.verts) and f.normal.y<-.18}
 comps=[]
 while candidates:
  stack=[candidates.pop()]; comp=set()
  while stack:
   f=stack.pop(); comp.add(f)
   for e in f.edges:
    for g in e.link_faces:
     if g in candidates: candidates.remove(g); stack.append(g)
  comps.append(comp)
 faces=max(comps,key=len) if comps else set(); verts={v for f in faces for v in f.verts}
 interior=[v for v in verts if v.link_faces and all(f in faces for f in v.link_faces)]
 if len(verts)>4 and interior:
  coords=[body.matrix_world@v.co for v in verts]; a=np.array([[1,side*q.x,q.z] for q in coords]); b=np.array([q.y for q in coords]); fit=np.linalg.lstsq(a,b,rcond=None)[0]
  inv=body.matrix_world.inverted()
  for v in interior:
   q=body.matrix_world@v.co; target=fit[0]+fit[1]*side*q.x+fit[2]*q.z
   q.y+=max(-.025,min(.025,target-q.y)); v.co=inv@q
 bm.normal_update()
 edges=[e for e in bm.edges if len(e.link_faces)==2 and all(f in faces for f in e.link_faces)]
 before=(len(bm.verts),len(bm.faces))
 if edges: bmesh.ops.dissolve_limit(bm,angle_limit=math.radians(12),use_dissolve_boundaries=False,verts=list(verts),edges=edges,delimit={'MATERIAL','SHARP'})
 print('SHIN',side,'selected faces',len(faces),'interior',len(interior),'counts',before,(len(bm.verts),len(bm.faces)))
# Reduce the two thin remnants above and below the back socket, blending at the neck.
def smooth(a,b,x):
 t=max(0.,min(1.,(x-a)/(b-a))); return t*t*(3-2*t)
changed=0
for v in bm.verts:
 q=body.matrix_world@v.co
 fade=smooth(.40,.53,q.z)*(1-smooth(.64,.76,q.z))*(1-smooth(.20,.36,abs(q.x)))
 if q.y>.12 and fade>0:
  q.y-=max(0,q.y-.12)*fade; v.co=body.matrix_world.inverted()@q; changed+=1
print('REAR VERTICES',changed)
bm.to_mesh(body.data); bm.free(); body.data.update()
# Explicitly mirror one side, retaining mirrored deform groups.
bpy.ops.object.select_all(action='DESELECT'); body.select_set(True); bpy.context.view_layer.objects.active=body
m=body.modifiers.new('Mirror rebuilt shin panels','MIRROR'); m.use_bisect_axis[0]=True; m.use_clip=True; m.use_mirror_merge=True; m.use_mirror_vertex_groups=True
while body.modifiers.find(m.name)>0: bpy.ops.object.modifier_move_up(modifier=m.name)
bpy.ops.object.modifier_apply(modifier=m.name)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks: t.mute=False
bpy.ops.object.select_all(action='DESELECT'); mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v38.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v38.blend'))
scene=bpy.context.scene; cam=scene.camera
for t in rig.animation_data.nla_tracks: t.mute=True
rig.data.pose_position='REST'; scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,'meshy-draft-v38-'+n+'.png'); bpy.ops.render.render(write_still=True)
