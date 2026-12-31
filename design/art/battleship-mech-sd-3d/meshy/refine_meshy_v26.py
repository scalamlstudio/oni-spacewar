import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v25.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
mat=bpy.data.materials['secondary']
# Replace the spherical fillers with low-sided joint sleeves that overlap the
# adjoining cut shells.  Each sleeve follows its corresponding limb bone.
for side,sign in (('L',1),('R',-1)):
 for kind,loc,size,bone in (
  ('Elbow',(sign*.86,-.20,.055),(.15,.155,.18),'arm.'+side),
  ('Hip',(sign*.344,-.24,-.69),(.17,.17,.22),'leg.'+side)):
  old=bpy.data.objects[kind+' joint.'+side]; bpy.data.objects.remove(old,do_unlink=True)
  bpy.ops.mesh.primitive_cylinder_add(vertices=12,radius=1,depth=2,location=loc)
  o=bpy.context.object; o.name=kind+' sleeve.'+side; o.scale=size
  bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
  bevel=o.modifiers.new('Joint rim bevel','BEVEL'); bevel.width=.025; bevel.segments=1
  bpy.context.view_layer.objects.active=o; bpy.ops.object.modifier_apply(modifier=bevel.name)
  o.data.materials.append(mat)
  group=o.vertex_groups.new(name=bone); group.add(list(range(len(o.data.vertices))),1.0,'REPLACE')
  world=o.matrix_world.copy(); o.parent=rig; o.matrix_world=world
  m=o.modifiers.new('Joint skin','ARMATURE'); m.object=rig
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v26.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v26.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v26-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False
 for frame in (6,12,18):
  scene.frame_set(frame); render('meshy-motion-v26-'+t.name+'-'+str(frame),views[1][1])
 if t.name in ('hit','down'):
  scene.frame_set(12)
  for n,loc in views: render('meshy-pose-v26-'+t.name+'-'+n,loc)
 t.mute=True
