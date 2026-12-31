import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v20.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
left=bpy.data.objects['Left gauntlet']; right=bpy.data.objects['Right gauntlet']
# Boolean triangulation differed slightly on the two hands: copy the positive
# hand geometry across the centre plane, retaining the right hand skin group.
right.data=left.data.copy()
for v in right.data.vertices: v.co.x=-v.co.x
for face in right.data.polygons: face.flip()
# Constrain only the outermost lower-foot vertices smoothly to the target
# sphere.  The rest of the 3 m figure and rig are unchanged.
body=bpy.data.objects['mesh_node']
for v in body.data.vertices:
 q=body.matrix_world@v.co; r=q.length
 if q.z < -.9 and r>1.76:
  target=min(r,1.795)
  factor=math.sqrt(max(0.,(target*target-q.z*q.z)/(q.x*q.x+q.y*q.y)))
  q.x*=factor; q.y*=factor
  v.co=body.matrix_world.inverted()@q
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v21.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v21.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v21-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 if t.name not in ('hit','down'): continue
 t.mute=False; scene.frame_set(12)
 for n,loc in views: render('meshy-pose-v21-'+t.name+'-'+n,loc)
 t.mute=True
