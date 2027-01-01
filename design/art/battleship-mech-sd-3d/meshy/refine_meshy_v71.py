import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v70.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R']
def smooth(a,b,x):
 t=max(0.,min(1.,(x-a)/(b-a)));return t*t*(3.-2.*t)
# Flatten the shoulders of the rear contact patch while keeping its central
# contact face and socket point fixed. A taper limits the move at the edge.
body=bpy.data.objects['mesh_node']
bm=bmesh.new();bm.from_mesh(body.data)
verts=[v for v in bm.verts if .16<abs(v.co.x)<.28 and .15<v.co.z<.48 and .111<v.co.y<.19]
changed=0
for v in verts:
 w=min(1.,max(0.,(.28-abs(v.co.x))/.05))*min(1.,max(0.,(abs(v.co.x)-.16)/.03))*min(1.,max(0.,(v.co.z-.15)/.04))*min(1.,max(0.,(.48-v.co.z)/.04))
 if w>0:
  v.co.y-=w*min(.025,max(0.,v.co.y-.11));changed+=1
print('REAR SHOULDER VERTICES',changed)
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
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v71.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v71.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v71-'+n+'.png');bpy.ops.render.render(write_still=True)

pack=bpy.data.objects['backpack'];pack.hide_render=True
for n,loc in [('side-unpacked',(8,0,.15)),('back-unpacked',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-v71-'+n+'.png');bpy.ops.render.render(write_still=True)
