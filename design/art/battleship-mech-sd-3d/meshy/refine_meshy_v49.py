import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v48.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R']
def smooth(a,b,x):
 t=max(0.,min(1.,(x-a)/(b-a)));return t*t*(3.-2.*t)
# Rebuild the largest continuous outer ankle surface, preserving its perimeter.
# Fit its interior to an angular plane, then dissolve redundant interior edges.
import numpy as np, math
bm=bmesh.new();bm.from_mesh(left.data);bm.normal_update()
faces={f for f in bm.faces if all(v.co.x>.55 and -1.40<v.co.z<-1.03 and -.8<v.co.y<.12 for v in f.verts) and f.normal.x>.05}
components=[]
while faces:
 stack=[faces.pop()];comp=set()
 while stack:
  f=stack.pop();comp.add(f)
  for e in f.edges:
   for other in e.link_faces:
    if other in faces:faces.remove(other);stack.append(other)
 components.append(comp)
components.sort(key=len,reverse=True);patch=components[1];verts={v for f in patch for v in f.verts}
interior=[v for v in verts if v.link_faces and all(f in patch for f in v.link_faces)]
a=np.array([[1,v.co.y,v.co.z] for v in verts]);b=np.array([v.co.x for v in verts]);coef=np.linalg.lstsq(a,b,rcond=None)[0]
for v in interior:
 target=coef[0]+coef[1]*v.co.y+coef[2]*v.co.z
 v.co.x+=max(-.04,min(.04,target-v.co.x))
bm.normal_update();edges=[e for e in bm.edges if len(e.link_faces)==2 and all(f in patch for f in e.link_faces)]
print('ADJACENT ANKLE PATCH',len(patch),'INTERIOR',len(interior),'BEFORE',len(bm.faces))
if edges:bmesh.ops.dissolve_limit(bm,angle_limit=math.radians(18),use_dissolve_boundaries=False,verts=list(verts),edges=edges,delimit={'MATERIAL','SHARP'})
print('AFTER',len(bm.faces));bm.to_mesh(left.data);bm.free();left.data.update()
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
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v49.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v49.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v49-'+n+'.png');bpy.ops.render.render(write_still=True)
