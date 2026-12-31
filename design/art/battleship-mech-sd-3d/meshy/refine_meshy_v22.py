import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v21.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
# Recessed articulated inserts fill the open cut ends while following each limb.
secondary=bpy.data.materials["secondary"]
for side,x in (("L",.86),("R",-.86)):
 for name,loc,scale,bone in (("Elbow joint",(x,-.10,.055),(.15,.12,.16),"arm."+side),("Hip joint",(x*.4,-.13,-.66),(.17,.14,.18),"leg."+side)):
  bpy.ops.mesh.primitive_uv_sphere_add(segments=20,ring_count=10,location=loc)
  o=bpy.context.object; o.name=name+"."+side; o.scale=scale
  bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
  o.data.materials.append(secondary)
  for f in o.data.polygons: f.use_smooth=True
  vg=o.vertex_groups.new(name=bone); vg.add(list(range(len(o.data.vertices))),1.0,"REPLACE")
  world=o.matrix_world.copy(); o.parent=rig; o.matrix_world=world
  m=o.modifiers.new("Joint skin","ARMATURE"); m.object=rig
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v22.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v22.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v22-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 if t.name not in ('hit','down'): continue
 t.mute=False; scene.frame_set(12)
 for n,loc in views: render('meshy-pose-v22-'+t.name+'-'+n,loc)
 t.mute=True
