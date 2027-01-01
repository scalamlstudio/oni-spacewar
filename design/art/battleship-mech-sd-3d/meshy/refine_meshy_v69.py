import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v68.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R']
def smooth(a,b,x):
 t=max(0.,min(1.,(x-a)/(b-a)));return t*t*(3.-2.*t)
# Replace one simply bounded outer-ankle patch with a triangulated panel.
import math
bm=bmesh.new();bm.from_mesh(left.data);bm.normal_update()
faces={f for f in bm.faces if all(v.co.x>.64 and -.50<v.co.y<-.25 and -1.48<v.co.z<-1.30 for v in f.verts) and f.normal.x>.05}
components=[]
while faces:
 stack=[faces.pop()];comp=set()
 while stack:
  f=stack.pop();comp.add(f)
  for e in f.edges:
   for g in e.link_faces:
    if g in faces:faces.remove(g);stack.append(g)
 components.append(comp)
patch=max(components,key=len)
boundary={e for f in patch for e in f.edges if sum(g in patch for g in e.link_faces)==1}
vertices={v for e in boundary for v in e.verts}
assert all(sum(e in boundary for e in v.link_edges)==2 for v in vertices)
internal_edges={e for f in patch for e in f.edges if e not in boundary}
interior={v for f in patch for v in f.verts if v not in vertices}
print('PATCH',len(patch),'BOUNDARY',len(boundary),'INTERIOR',len(interior))
bmesh.ops.delete(bm,geom=list(patch),context='FACES_ONLY')
bmesh.ops.delete(bm,geom=list(internal_edges),context='EDGES')
bmesh.ops.delete(bm,geom=[v for v in interior if v.is_valid],context='VERTS')
res=bmesh.ops.holes_fill(bm,edges=list(boundary),sides=0)
print('FILLED',len(res['faces']))
assert len(res['faces'])==1
bmesh.ops.triangulate(bm,faces=res['faces'],ngon_method='BEAUTY',quad_method='BEAUTY')
bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.normal_update()
print('boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges))
assert all(e.is_manifold for e in bm.edges)
bm.to_mesh(left.data);bm.free();left.data.update()
# Mirror the adjusted closed left leg exactly and swap the leg groups.
right.data=left.data.copy()
for v in right.data.vertices:v.co.x=-v.co.x
for poly in right.data.polygons:poly.flip()
gl=right.vertex_groups['leg.L'];gr=right.vertex_groups['leg.R']
for v in right.data.vertices:
 def w(g):
  try:return g.weight(v.index)
  except RuntimeError:return 0.
 a,b=w(gl),w(gr)
 for g in (gl,gr):
  try:g.remove([v.index])
  except RuntimeError:pass
 if b:gl.add([v.index],b,'REPLACE')
 if a:gr.add([v.index],a,'REPLACE')
right.data.update()
for obj in (left,right):
 bm=bmesh.new();bm.from_mesh(obj.data);print(obj.name,'boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert all(e.is_manifold for e in bm.edges);bm.free()
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v69.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v69.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v69-'+n+'.png');bpy.ops.render.render(write_still=True)
