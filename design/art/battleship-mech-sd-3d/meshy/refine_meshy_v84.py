import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v81.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R']
# Rebuild the foot below the ankle as a connected, planar, tapered shell.
# A bisected loop preserves the fitted upper leg and its skinning weights.
import math
bm=bmesh.new();bm.from_mesh(left.data)
zcut=-1.20
bmesh.ops.bisect_plane(bm,geom=list(bm.verts)+list(bm.edges)+list(bm.faces),dist=1e-6,plane_co=(0,0,zcut),plane_no=(0,0,1),clear_inner=True)
edges=[e for e in bm.edges if e.is_boundary]
verts={v for e in edges for v in e.verts}
assert len(edges)>8 and all(sum(e in edges for e in v.link_edges)==2 for v in verts)
start=next(iter(verts));loop=[start];prev=None;cur=start
while True:
 choices=[e.other_vert(cur) for e in cur.link_edges if e in edges and e.other_vert(cur) is not prev]
 nxt=choices[0]
 if nxt is start:break
 assert nxt not in loop
 loop.append(nxt);prev,cur=cur,nxt
assert len(loop)==len(verts)
# Project each ray to a chamfered rectangular perimeter; corresponding vertices
# retain their order, producing broad straight panels and a watertight sole.
cx,cy=.49,-.35
def perimeter(v,rx,ry,clip):
 dx,dy=v.co.x-cx,v.co.y-cy
 scale=min(rx/abs(dx) if abs(dx)>1e-9 else 1e9,ry/abs(dy) if abs(dy)>1e-9 else 1e9,clip/(abs(dx)/rx+abs(dy)/ry) if abs(dx)+abs(dy)>1e-9 else 1e9)
 return cx+dx*scale,cy+dy*scale
deform=bm.verts.layers.deform.verify()
previous=loop
for z,rx,ry,clip in [(-1.37,.265,.34,1.65),(-1.49,.285,.365,1.62)]:
 ring=[]
 for v in loop:
  x,y=perimeter(v,rx,ry,clip);y-=.18*max(0.,min(1.,(cy-y)/.32));nv=bm.verts.new((x,y,z));
  for group,weight in v[deform].items(): nv[deform][group]=weight
  ring.append(nv)
 for i in range(len(loop)):
  j=(i+1)%len(loop);bm.faces.new((previous[i],previous[j],ring[j],ring[i]))
 previous=ring
sole=bm.faces.new(tuple(reversed(previous)))
bmesh.ops.triangulate(bm,faces=[sole],ngon_method='BEAUTY')
bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.normal_update()
print('REBUILT FOOT',len(loop),'boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges),'volume',bm.calc_volume(signed=True))
assert all(e.is_manifold for e in bm.edges) and bm.calc_volume(signed=True)>.2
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
# Even the exposed rear shoulder armour without moving the pack contact.
body=bpy.data.objects['mesh_node']
count=0
for v in body.data.vertices:
 q=v.co
 if .16<abs(q.x)<.26 and .16<q.z<.55 and .035<q.y<.125:
  wx=min(1.,(abs(q.x)-.16)/.025,(.26-abs(q.x))/.025); wz=min(1.,(q.z-.16)/.06,(.55-q.z)/.06)
  q.y += max(0.,wx*wz)*(.085-q.y)*.35; count+=1
body.data.update();print('REAR VERTICES',count);assert count>0
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v84.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v84.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v84-'+n+'.png');bpy.ops.render.render(write_still=True)

# Find the frame of maximum single-bone angular displacement in each clip.
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=True
for t in rig.animation_data.nla_tracks:
 t.mute=False; samples=[]
 for frame in range(1,25):
  scene.frame_set(frame)
  score=max((b.matrix_basis.to_quaternion().angle for b in rig.pose.bones),default=0)
  samples.append((score,frame))
 score,frame=max(samples);print('MAX_BONE_ANGLE',t.name,frame,score)
 for n,loc in [('rear',(0,8,.15)),('rearquarter',(6,8,1.2))]:
  scene.frame_set(frame);cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-v84-'+t.name+'-'+n+'.png');bpy.ops.render.render(write_still=True)
 t.mute=True
