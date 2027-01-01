import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v43.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
body=bpy.data.objects['mesh_node'];pack=bpy.data.objects['backpack'];mount=bpy.data.objects['backpack_mount']
# Relax the narrow crease at the upper edge of the back contact face.
# Vertices at the socket centre remain fixed, preserving the pack contact.
bm=bmesh.new();bm.from_mesh(body.data)
verts=[v for v in bm.verts if abs(v.co.x)<.26 and .45<v.co.z<.60 and v.co.y>.07]
print('REAR CREASE VERTICES',len(verts))
for i in range(3): bmesh.ops.smooth_vert(bm,verts=verts,factor=.22,use_axis_x=True,use_axis_y=True,use_axis_z=True)
bm.normal_update();bm.to_mesh(body.data);bm.free();body.data.update()
bpy.ops.object.select_all(action='DESELECT');body.select_set(True);bpy.context.view_layer.objects.active=body
m=body.modifiers.new('Restore bilateral back','MIRROR');m.use_bisect_axis[0]=True;m.use_clip=True;m.use_mirror_merge=True;m.use_mirror_vertex_groups=True
while body.modifiers.find(m.name)>0:bpy.ops.object.modifier_move_up(modifier=m.name)
bpy.ops.object.modifier_apply(modifier=m.name)
bm=bmesh.new();bm.from_mesh(body.data);print('BODY',len(bm.faces),'boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges));bm.free()
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT')
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v44.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v44.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v44-'+n+'.png');bpy.ops.render.render(write_still=True)
pack.hide_render=True;cam.location=(6,8,1.2);cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-v44-back-unpacked.png');bpy.ops.render.render(write_still=True)
