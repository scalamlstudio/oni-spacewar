import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v24.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
# Recess the joint inserts within the leg and gauntlet shells.
for o in rig.children:
 if o.name.startswith("Hip joint"):
  for v in o.data.vertices: v.co*=.78
  o.location.y-=.04
 elif o.name.startswith("Elbow joint"):
  for v in o.data.vertices: v.co*=.85
  o.location.y-=.025
# Continue planar reduction, preserving material transitions.
import bmesh
for o in [bpy.data.objects[n] for n in ("mesh_node","Full hip skirt","Left gauntlet","Right gauntlet")]:
 bpy.ops.object.select_all(action="DESELECT"); o.select_set(True); bpy.context.view_layer.objects.active=o
 m=o.modifiers.new("Planar plate reduction","DECIMATE"); m.decimate_type="DISSOLVE"; m.angle_limit=math.radians(12); m.delimit={"MATERIAL"}
 while o.modifiers.find(m.name)>0: bpy.ops.object.modifier_move_up(modifier=m.name)
 bpy.ops.object.modifier_apply(modifier=m.name)
 bm=bmesh.new(); bm.from_mesh(o.data); bm.normal_update()
 for e in bm.edges:
  if len(e.link_faces)==2 and e.calc_face_angle(0)>math.radians(35): e.smooth=False
 bm.to_mesh(o.data); bm.free(); o.data.update()
# Restore near-centre seam symmetry after dissolving.
from mathutils import kdtree
body=bpy.data.objects["mesh_node"]; kd=kdtree.KDTree(len(body.data.vertices))
for v in body.data.vertices: kd.insert(v.co,v.index)
kd.balance()
for v in body.data.vertices:
 if 0<abs(v.co.x)<.03:
  _,_,d=kd.find(Vector((-v.co.x,v.co.y,v.co.z)))
  if d>.005: v.co.x=0
# Planar dissolve can choose different diagonals on the two halves. Rebuild
# the paired centre shells from one half and mirror their bone groups as well.
for name in ('mesh_node','Full hip skirt'):
 o=bpy.data.objects[name]
 bpy.ops.object.select_all(action='DESELECT'); o.select_set(True); bpy.context.view_layer.objects.active=o
 m=o.modifiers.new('Restore symmetric centre shells','MIRROR')
 m.use_bisect_axis[0]=True; m.use_clip=True; m.use_mirror_merge=True; m.use_mirror_vertex_groups=True
 while o.modifiers.find(m.name)>0: bpy.ops.object.modifier_move_up(modifier=m.name)
 bpy.ops.object.modifier_apply(modifier=m.name)
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v25.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v25.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v25-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 t.mute=False; scene.frame_set(12)
 for n,loc in views: render('meshy-pose-v25-'+t.name+'-'+n,loc)
 t.mute=True
