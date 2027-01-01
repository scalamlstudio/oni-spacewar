import bpy,bmesh,os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v73.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
left=bpy.data.objects['Leg L'];right=bpy.data.objects['Leg R']
def smooth(a,b,x):
 t=max(0.,min(1.,(x-a)/(b-a)));return t*t*(3.-2.*t)
# Flatten the broad outer lower ankle toward a single inclined side plane.
changed=0
for v in left.data.vertices:
 q=v.co
 f=smooth(.55,.66,q.x)*smooth(-.50,-.37,q.y)*(1-smooth(.02,.15,q.y))*smooth(-1.49,-1.42,q.z)*(1-smooth(-1.23,-1.15,q.z))
 if f>0:
  target=.70+.12*(q.z+1.35)
  q.x+=f*max(-.035,min(.035,target-q.x));changed+=1
print('ANKLE VERTICES',changed);left.data.update()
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
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v74.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v74.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v74-'+n+'.png');bpy.ops.render.render(write_still=True)
