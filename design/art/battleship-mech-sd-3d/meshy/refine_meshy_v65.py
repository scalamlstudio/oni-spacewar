import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v64.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Leg L']
# Fit a faceted top surface into the front of the existing foot.
def ring(z,xlo,xhi,ylo,yhi,c):
 return [(x,y,z) for x,y in [(xlo+c,ylo),(xhi-c,ylo),(xhi,ylo+c),(xhi,yhi-c),(xhi-c,yhi),(xlo+c,yhi),(xlo,yhi-c),(xlo,ylo+c)]]
rings=[ring(-1.46,.22,.78,-.80,-.16,.04),ring(-1.34,.24,.76,-.75,-.16,.04),ring(-1.30,.28,.72,-.69,-.19,.04)]
verts=[v for r in rings for v in r];faces=[tuple(reversed(range(8)))]
for k in range(2):
 for i in range(8):
  j=(i+1)%8;faces.append((k*8+i,k*8+j,(k+1)*8+j,(k+1)*8+i))
faces.append(tuple(range(16,24)))
mesh=bpy.data.meshes.new('Ankle trial');mesh.from_pydata(verts,[],faces);mesh.update();tool=bpy.data.objects.new('Ankle trial',mesh);bpy.context.collection.objects.link(tool)
bm=bmesh.new();bm.from_mesh(mesh);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));volume=bm.calc_volume(signed=True);print('TOOL VOLUME',volume)
if volume<0:bmesh.ops.reverse_faces(bm,faces=list(bm.faces))
bm.to_mesh(mesh);bm.free();mesh.update()
bpy.ops.object.select_all(action='DESELECT');left.select_set(True);bpy.context.view_layer.objects.active=left
m=left.modifiers.new('Trial union','BOOLEAN');m.operation='UNION';m.solver='FLOAT';m.object=tool
while left.modifiers.find(m.name)>0:bpy.ops.object.modifier_move_up(modifier=m.name)
bpy.ops.object.modifier_apply(modifier=m.name)
bpy.data.objects.remove(tool,do_unlink=True)
bm=bmesh.new();bm.from_mesh(left.data);volume=bm.calc_volume(signed=True)
print('RESULT',len(bm.verts),len(bm.faces),'volume',volume,'nonmanifold',sum(not e.is_manifold for e in bm.edges))
assert len(bm.faces)>400 and volume>.20 and all(e.is_manifold for e in bm.edges)
bm.free()
right=bpy.data.objects['Leg R']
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
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v65.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v65.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v65-'+n+'.png');bpy.ops.render.render(write_still=True)
