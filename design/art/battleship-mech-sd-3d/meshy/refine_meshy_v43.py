import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v41.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
# A closed chamfered plate with a recessed centre becomes part of the
# original closed gauntlet using a local union, not an overlapping overlay.
def ring(cx,zc,wx,hz,cut,y):
 return [(cx+dx,y,zc+dz) for dx,dz in [(-wx+cut,-hz),(wx-cut,-hz),(wx,-hz+cut),(wx,hz-cut),(wx-cut,hz),(-wx+cut,hz),(-wx,hz-cut),(-wx,-hz+cut)]]
cx=.86;zc=-.30
rings=[ring(cx,zc,.215,.21,.045,-.32),ring(cx,zc,.225,.22,.055,-.48),ring(cx,zc,.19,.19,.045,-.60),ring(cx,zc+.025,.105,.075,.022,-.602),ring(cx,zc+.025,.08,.052,.016,-.584)]
verts=[v for r in rings for v in r];faces=[tuple(reversed(range(8)))];mats=[0]
for k in range(4):
 for i in range(8):
  j=(i+1)%8;faces.append((k*8+i,k*8+j,(k+1)*8+j,(k+1)*8+i));mats.append(1 if k==3 else 0)
faces.append(tuple(range(32,40)));mats.append(1)
mesh=bpy.data.meshes.new('Gauntlet plate');mesh.from_pydata(verts,[],faces);mesh.update();shell=bpy.data.objects.new('Gauntlet plate temporary',mesh);bpy.context.collection.objects.link(shell)
for n in ('primary','secondary'):mesh.materials.append(bpy.data.materials[n])
for f,mi in zip(mesh.polygons,mats):f.material_index=mi
for o in (shell,bpy.data.objects['Left gauntlet']):
 bm=bmesh.new();bm.from_mesh(o.data);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.to_mesh(o.data);bm.free();o.data.update()
left=bpy.data.objects['Left gauntlet'];right=bpy.data.objects['Right gauntlet']
bpy.ops.object.select_all(action='DESELECT');left.select_set(True);bpy.context.view_layer.objects.active=left
mod=left.modifiers.new('Integrate gauntlet plate','BOOLEAN');mod.operation='UNION';mod.solver='EXACT';mod.object=shell
while left.modifiers.find(mod.name)>0:bpy.ops.object.modifier_move_up(modifier=mod.name)
bpy.ops.object.modifier_apply(modifier=mod.name)
bm=bmesh.new();bm.from_mesh(left.data);print('GAUNTLET',len(bm.faces),'boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert all(e.is_manifold for e in bm.edges);bm.free();bpy.data.objects.remove(shell,do_unlink=True)
# Mirror the new surface and swap the arm groups.
right.data=left.data.copy()
for v in right.data.vertices:v.co.x=-v.co.x
for f in right.data.polygons:f.flip()
gl=right.vertex_groups['arm.L'];gr=right.vertex_groups['arm.R']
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
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v43.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v43.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v43-'+n+'.png');bpy.ops.render.render(write_still=True)
