import bpy, os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v39.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1);bpy.context.view_layer.update()
body=bpy.data.objects['mesh_node']
# Remove only fully enclosed original faces; retain boundary-crossing faces
# for later seam reconstruction.  Shells stay separate, closed armour parts.
import bmesh
from mathutils.bvhtree import BVHTree
bm=bmesh.new(); bm.from_mesh(body.data); deps=bpy.context.evaluated_depsgraph_get()
for side in ('L','R'):
 shell=bpy.data.objects['Shin armour '+side]; tree=BVHTree.FromObject(shell,deps)
 def inside(v):
  q=shell.matrix_world.inverted()@(body.matrix_world@v.co)
  hit,n,idx,dist=tree.find_nearest(q)
  return hit is not None and (q-hit).dot(n)<-.002
 faces=[f for f in bm.faces if all(inside(v) for v in f.verts)]
 print('ENCLOSED FACES REMOVED',side,len(faces));bmesh.ops.delete(bm,geom=faces,context='FACES_ONLY')
bm.to_mesh(body.data);bm.free();body.data.update()
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v40.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v40.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v40-'+n+'.png');bpy.ops.render.render(write_still=True)
