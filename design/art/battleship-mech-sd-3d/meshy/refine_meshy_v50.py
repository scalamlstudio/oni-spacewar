import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v49.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Left gauntlet'];right=bpy.data.objects['Right gauntlet']
# Cut an inset into the existing outer gauntlet rather than adding a second plate.
bpy.ops.mesh.primitive_cube_add(size=1,location=(1.20,-.25,-.30));tool=bpy.context.object;tool.name='Temporary side inset cutter';tool.dimensions=(.20,.23,.22)
bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
m=tool.modifiers.new('Chamfer','BEVEL');m.width=.025;m.segments=1;bpy.context.view_layer.objects.active=tool;bpy.ops.object.modifier_apply(modifier=m.name)
for o in (left,tool):
 bm=bmesh.new();bm.from_mesh(o.data);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.to_mesh(o.data);bm.free();o.data.update()
bpy.ops.object.select_all(action='DESELECT');left.select_set(True);bpy.context.view_layer.objects.active=left
m=left.modifiers.new('Inset side panel','BOOLEAN');m.operation='DIFFERENCE';m.solver='EXACT';m.object=tool
while left.modifiers.find(m.name)>0:bpy.ops.object.modifier_move_up(modifier=m.name)
print('BEFORE',len(left.data.polygons));bpy.ops.object.modifier_apply(modifier=m.name);bpy.data.objects.remove(tool,do_unlink=True)
bm=bmesh.new();bm.from_mesh(left.data);print('AFTER',len(bm.faces),'boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert all(e.is_manifold for e in bm.edges);bm.free()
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
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v50.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v50.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v50-'+n+'.png');bpy.ops.render.render(write_still=True)
