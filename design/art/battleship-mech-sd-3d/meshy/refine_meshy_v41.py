import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v39.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
body=bpy.data.objects['mesh_node']
# The source mesh has three closed connected components: torso and two legs.
# Isolate each closed leg first, then union it with its corresponding shin.
def keep_region(obj,region):
 bm=bmesh.new();bm.from_mesh(obj.data)
 todo=set(bm.faces);components=[]
 while todo:
  stack=[todo.pop()];faces=[]
  while stack:
   f=stack.pop();faces.append(f)
   for e in f.edges:
    for g in e.link_faces:
     if g in todo:todo.remove(g);stack.append(g)
  verts={v for f in faces for v in f.verts}
  center=sum(v.co.x for v in verts)/len(verts); top=max(v.co.z for v in verts)
  name='torso' if top>0 else ('L' if center>0 else 'R')
  components.append((name,faces))
 assert {name for name,_ in components}=={'torso','L','R'}
 remove=[f for name,faces in components if name!=region for f in faces]
 bmesh.ops.delete(bm,geom=remove,context='FACES')
 loose=[v for v in bm.verts if not v.link_faces];bmesh.ops.delete(bm,geom=loose,context='VERTS')
 bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.to_mesh(obj.data);bm.free();obj.data.update()
for side in ('L','R'):
 leg=body.copy();leg.data=body.data.copy();bpy.context.collection.objects.link(leg);leg.name='Leg '+side
 keep_region(leg,side)
 shell=bpy.data.objects['Shin armour '+side]
 bm=bmesh.new();bm.from_mesh(shell.data);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.to_mesh(shell.data);bm.free();shell.data.update()
 bpy.ops.object.select_all(action='DESELECT');leg.select_set(True);bpy.context.view_layer.objects.active=leg
 m=leg.modifiers.new('Integrate shin shell','BOOLEAN');m.operation='UNION';m.solver='EXACT';m.object=shell
 while leg.modifiers.find(m.name)>0:bpy.ops.object.modifier_move_up(modifier=m.name)
 print('LEG BEFORE',side,len(leg.data.polygons));bpy.ops.object.modifier_apply(modifier=m.name)
 bm=bmesh.new();bm.from_mesh(leg.data);boundary=sum(e.is_boundary for e in bm.edges);nonmanifold=sum(not e.is_manifold for e in bm.edges);print('LEG AFTER',side,len(bm.faces),'boundary',boundary,'nonmanifold',nonmanifold);bm.free()
 assert boundary==0 and nonmanifold==0
 bpy.data.objects.remove(shell,do_unlink=True)
# Mirror the completed left leg exactly, including its deform-group names.
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R'];right.data=left.data.copy()
for v in right.data.vertices: v.co.x=-v.co.x
for f in right.data.polygons: f.flip()
gl=right.vertex_groups['leg.L'];gr=right.vertex_groups['leg.R']
for v in right.data.vertices:
 def weight(g):
  try:return g.weight(v.index)
  except RuntimeError:return 0.0
 wl,wr=weight(gl),weight(gr)
 for g in (gl,gr):
  try:g.remove([v.index])
  except RuntimeError:pass
 if wr>0:gl.add([v.index],wr,'REPLACE')
 if wl>0:gr.add([v.index],wl,'REPLACE')
right.data.update()
keep_region(body,'torso')
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v41.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v41.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v41-'+n+'.png');bpy.ops.render.render(write_still=True)
