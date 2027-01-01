import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v53.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Left gauntlet'];right=bpy.data.objects['Right gauntlet']
# Restore the pre-front-plate gauntlet, keeping all later body and leg work.
with bpy.data.libraries.load(os.path.join(p,'mech_default_meshy_draft_v41.blend'),link=False) as (src,dst):dst.objects=['Left gauntlet']
old=dst.objects[0];left.data=old.data.copy();bpy.data.objects.remove(old,do_unlink=True)
# Fit a single side-facing armour panel with inset into that closed mesh.
def ring(x,wy,hz,c):
 yc=-.25;zc=-.30
 return [(x,yc+dy,zc+dz) for dy,dz in [(-wy+c,-hz),(wy-c,-hz),(wy,-hz+c),(wy,hz-c),(wy-c,hz),(-wy+c,hz),(-wy,hz-c),(-wy,-hz+c)]]
rings=[ring(.88,.18,.20,.045),ring(1.13,.185,.205,.05),ring(1.18,.15,.19,.035),ring(1.182,.095,.13,.018),ring(1.168,.071,.105,.015)]
verts=[v for r in rings for v in r];faces=[tuple(reversed(range(8)))];mats=[0]
for k in range(4):
 for i in range(8):
  j=(i+1)%8;faces.append((k*8+i,k*8+j,(k+1)*8+j,(k+1)*8+i));mats.append(1 if k==3 else 0)
faces.append(tuple(range(32,40)));mats.append(1)
mesh=bpy.data.meshes.new('Side armour');mesh.from_pydata(verts,[],faces);mesh.update();tool=bpy.data.objects.new('Temporary side armour',mesh);bpy.context.collection.objects.link(tool)
for n in ('primary','secondary'):mesh.materials.append(bpy.data.materials[n])
for f,i in zip(mesh.polygons,mats):f.material_index=i
for obj in (left,tool):
 bm=bmesh.new();bm.from_mesh(obj.data);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.to_mesh(obj.data);bm.free();obj.data.update()
bpy.ops.object.select_all(action='DESELECT');left.select_set(True);bpy.context.view_layer.objects.active=left
m=left.modifiers.new('Integrate side armour','BOOLEAN');m.operation='UNION';m.solver='EXACT';m.object=tool
while left.modifiers.find(m.name)>0:bpy.ops.object.modifier_move_up(modifier=m.name)
bpy.ops.object.modifier_apply(modifier=m.name);bpy.data.objects.remove(tool,do_unlink=True)
bm=bmesh.new();bm.from_mesh(left.data);print('GAUNTLET',len(bm.faces),'boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert all(e.is_manifold for e in bm.edges);bm.free()
# The source library adds duplicate materials; reuse the project's zones and
# explicitly shade the recess created by the union with secondary grey.
for slot,mat in enumerate(left.data.materials):
 if mat and mat.name.split('.')[0] in ('primary','secondary','accent','glow'):
  left.data.materials[slot]=bpy.data.materials[mat.name.split('.')[0]]
secondary=next((i for i,mat in enumerate(left.data.materials) if mat and mat.name=='secondary'),None)
if secondary is None:left.data.materials.append(bpy.data.materials['secondary']);secondary=len(left.data.materials)-1
for face in left.data.polygons:
 c=face.center
 if c.x>1.16 and abs(c.y+.25)<.11 and abs(c.z+.30)<.15:face.material_index=secondary
g=left.vertex_groups['arm.L'];indices=[v.index for v in left.data.vertices if not v.groups]
if indices:g.add(indices,1.,'REPLACE')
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
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v54.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v54.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v54-'+n+'.png');bpy.ops.render.render(write_still=True)
