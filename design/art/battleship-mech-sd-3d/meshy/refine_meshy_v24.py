import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v23.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
# Soften the skirt blend to retain plate shape while following the legs.
skirt=bpy.data.objects["Full hip skirt"]
root=skirt.vertex_groups["root"]; lg=skirt.vertex_groups["leg.L"]; rg=skirt.vertex_groups["leg.R"]
for v in skirt.data.vertices:
 q=skirt.matrix_world@v.co
 t=.58*max(0.,min(1.,(-q.z-.48)/.24))*max(0.,min(1.,(abs(q.x)-.08)/.12))
 root.add([v.index],1-t,"REPLACE")
 (lg if q.x>=0 else rg).add([v.index],t,"REPLACE")
# Tuck dark inserts further inside the armour, symmetrically.
for o in rig.children:
 if o.name.startswith(("Elbow joint","Hip joint")): o.location.y-=.07
# Dissolve nearly coplanar faces while retaining material boundaries.
import bmesh
for o in [bpy.data.objects[n] for n in ("mesh_node","Full hip skirt","Left gauntlet","Right gauntlet")]:
 bpy.ops.object.select_all(action="DESELECT"); o.select_set(True); bpy.context.view_layer.objects.active=o
 m=o.modifiers.new("Planar plate reduction","DECIMATE"); m.decimate_type="DISSOLVE"; m.angle_limit=math.radians(8); m.delimit={"MATERIAL"}
 while o.modifiers.find(m.name)>0: bpy.ops.object.modifier_move_up(modifier=m.name)
 bpy.ops.object.modifier_apply(modifier=m.name)
 bm=bmesh.new(); bm.from_mesh(o.data); bm.normal_update()
 for e in bm.edges:
  if len(e.link_faces)==2 and e.calc_face_angle(0)>math.radians(35): e.smooth=False
 bm.to_mesh(o.data); bm.free(); o.data.update()
# A single near-centre vertex survived the dissolve on one side only; place
# this back-shell seam point on the centre plane, retaining its adjacent faces.
from mathutils import kdtree
body=bpy.data.objects['mesh_node']; kd=kdtree.KDTree(len(body.data.vertices))
for v in body.data.vertices: kd.insert(v.co,v.index)
kd.balance()
for v in body.data.vertices:
 if 0 < abs(v.co.x) < .03:
  _,_,distance=kd.find(Vector((-v.co.x,v.co.y,v.co.z)))
  if distance>.005: v.co.x=0
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v24.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v24.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v24-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 if t.name not in ('hit','down'): continue
 t.mute=False; scene.frame_set(12)
 for n,loc in views: render('meshy-pose-v24-'+t.name+'-'+n,loc)
 t.mute=True
