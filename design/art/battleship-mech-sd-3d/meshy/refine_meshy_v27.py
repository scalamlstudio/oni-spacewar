import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v26.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
# Shorten the dark joint sleeves and tuck them forward under the armour.
for o in rig.children:
 if o.name.startswith(("Hip sleeve","Elbow sleeve")):
  for v in o.data.vertices: v.co.z*=.72
  o.location.y-=.04
  # The lower cap sits within the limb shell; keep the exposed top closed.
  import bmesh
  bm=bmesh.new(); bm.from_mesh(o.data); bm.normal_update()
  caps=[f for f in bm.faces if f.normal.z<-.99 and len(f.verts)>4]
  bmesh.ops.delete(bm,geom=caps,context='FACES_ONLY'); bm.to_mesh(o.data); bm.free()
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v27.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v27.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v27-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v27-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v27-'+t.name+'-'+n,loc)
 t.mute=True
