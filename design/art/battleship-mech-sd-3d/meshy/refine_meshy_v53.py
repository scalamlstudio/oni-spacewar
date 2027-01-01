import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v52.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R']
def smooth(a,b,x):
 t=max(0.,min(1.,(x-a)/(b-a)));return t*t*(3.-2.*t)
# Relax only the upper rear transition; keep the socket contact face fixed.
body=bpy.data.objects['mesh_node']
bm=bmesh.new();bm.from_mesh(body.data)
verts=[v for v in bm.verts if abs(v.co.x)<.26 and .46<v.co.z<.59 and v.co.y>.07]
print('REAR TRANSITION',len(verts))
before=[v.co.copy() for v in verts]
bmesh.ops.smooth_vert(bm,verts=verts,factor=.18,use_axis_x=True,use_axis_y=True,use_axis_z=True)
print('VERTICES MOVED',sum((v.co-o).length>1e-6 for v,o in zip(verts,before)))
bm.normal_update();bm.to_mesh(body.data);bm.free();body.data.update()
bpy.ops.object.select_all(action='DESELECT');body.select_set(True);bpy.context.view_layer.objects.active=body
m=body.modifiers.new('Restore bilateral back','MIRROR');m.use_bisect_axis[0]=True;m.use_clip=True;m.use_mirror_merge=True;m.use_mirror_vertex_groups=True
while body.modifiers.find(m.name)>0:bpy.ops.object.modifier_move_up(modifier=m.name)
bpy.ops.object.modifier_apply(modifier=m.name)
for obj in (body,left,right):
 bm=bmesh.new();bm.from_mesh(obj.data);print(obj.name,'boundary',sum(e.is_boundary for e in bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges));assert all(e.is_manifold for e in bm.edges);bm.free()
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v53.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v53.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v53-'+n+'.png');bpy.ops.render.render(write_still=True)

pack=bpy.data.objects['backpack'];pack.hide_render=True
for n,loc in [('side-unpacked',(8,0,.15)),('back-unpacked',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-v53-'+n+'.png');bpy.ops.render.render(write_still=True)
