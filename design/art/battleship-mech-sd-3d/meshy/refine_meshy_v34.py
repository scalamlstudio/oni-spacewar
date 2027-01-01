import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v33.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
body=bpy.data.objects['mesh_node']
# Rebuild broad front patches in the existing meshes: flatten the interior
# toward a fitted surface and dissolve eligible internal edges. Boundary
# vertices, surrounding plate outlines, material zones and deform data stay.
import bmesh, numpy as np
def rebuild(o,kind):
 bm=bmesh.new(); bm.from_mesh(o.data); bm.normal_update()
 def inside(v):
  q=o.matrix_world@v.co; x=abs(q.x)
  if kind=="gauntlet": return .68<x<1.08 and -.55<q.z<-.14 and q.y<-.49
  return .24<x<.68 and -1.34<q.z<-.83 and q.y<-.37
 faces={f for f in bm.faces if sum(inside(v) for v in f.verts)>=max(1,len(f.verts)-1) and f.normal.y<-.20}
 if kind in ("gauntlet", "shin"):
  todo=set(faces); comps=[]
  while todo:
   stack=[todo.pop()]; comp=set()
   while stack:
    f=stack.pop(); comp.add(f)
    for e in f.edges:
     for g in e.link_faces:
      if g in todo: todo.remove(g); stack.append(g)
   comps.append(comp)
  faces=max(comps,key=len) if comps else set()
 verts={v for f in faces for v in f.verts}
 interior=[v for v in verts if v.link_faces and all(f in faces for f in v.link_faces)]
 if len(verts)>4 and interior:
  coords=[o.matrix_world@v.co for v in verts]; a=np.array([[1,abs(q.x),q.z] for q in coords]); b=np.array([q.y for q in coords]); coef=np.linalg.lstsq(a,b,rcond=None)[0]
  inv=o.matrix_world.inverted()
  for v in interior:
   q=o.matrix_world@v.co; target=coef[0]+coef[1]*abs(q.x)+coef[2]*q.z
   q.y+=max(-.06,min(.06,target-q.y)); v.co=inv@q
 bm.normal_update()
 edges=[e for e in bm.edges if len(e.link_faces)==2 and all(f in faces for f in e.link_faces)]
 before=(len(bm.verts),len(bm.faces));
 if edges: bmesh.ops.dissolve_limit(bm,angle_limit=math.radians(22),use_dissolve_boundaries=False,verts=list(verts),edges=edges,delimit={"MATERIAL","SHARP"})
 print("PANEL_REBUILD",o.name,"faces_selected",len(faces),"interior",len(interior),"before",before,"after",(len(bm.verts),len(bm.faces)))
 bm.to_mesh(o.data); bm.free(); o.data.update()
left=bpy.data.objects["Left gauntlet"]; right=bpy.data.objects["Right gauntlet"]
rebuild(left,"gauntlet")
# Lengthen closed joint covers into the adjoining armor in their local axis.
for o in rig.children:
 if o.name.startswith(("Hip sleeve", "Elbow sleeve")):
  for v in o.data.vertices:
   v.co.z += .035 if v.co.z > 0 else -.025
# Mirror the rebuilt source geometry and restore the right arm group.
right.data=left.data.copy()
for v in right.data.vertices: v.co.x=-v.co.x
for f in right.data.polygons: f.flip()
ids=list(range(len(right.data.vertices)))
right.vertex_groups["arm.L"].remove(ids); right.vertex_groups["arm.R"].add(ids,1.,"REPLACE")
rebuild(body,"shin")
# Re-establish exact mirrored central topology and mirrored bone groups.
bpy.ops.object.select_all(action="DESELECT"); body.select_set(True); bpy.context.view_layer.objects.active=body
m=body.modifiers.new("Mirror rebuilt shin","MIRROR"); m.use_bisect_axis[0]=True; m.use_clip=True; m.use_mirror_merge=True; m.use_mirror_vertex_groups=True
while body.modifiers.find(m.name)>0: bpy.ops.object.modifier_move_up(modifier=m.name)
bpy.ops.object.modifier_apply(modifier=m.name)
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v34.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v34.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v34-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v34-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v34-'+t.name+'-'+n,loc)
 t.mute=True
