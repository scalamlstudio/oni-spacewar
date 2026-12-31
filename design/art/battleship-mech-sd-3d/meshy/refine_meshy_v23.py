import bpy, os, math
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v22.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
# Repair mirrored gauntlet skin: the copied vertex groups carried the opposite arm.
right=bpy.data.objects["Right gauntlet"]
ids=list(range(len(right.data.vertices)))
right.vertex_groups["arm.L"].remove(ids)
right.vertex_groups["arm.R"].add(ids,1.0,"REPLACE")
# Blend the bottom of the continuous skirt into each leg at the cut seam.
skirt=bpy.data.objects["Full hip skirt"]
root=skirt.vertex_groups["root"]; lg=skirt.vertex_groups["leg.L"]; rg=skirt.vertex_groups["leg.R"]
for v in skirt.data.vertices:
 q=skirt.matrix_world@v.co
 t=max(0.,min(1.,(-q.z-.48)/.24))*max(0.,min(1.,(abs(q.x)-.08)/.12))
 if t>0:
  root.add([v.index],1-t,"REPLACE"); (lg if q.x>=0 else rg).add([v.index],t,"REPLACE")
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in rig.children: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v23.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v23.blend'))
scene=bpy.context.scene; cam=scene.camera
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
views=[('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
for n,loc in views: render('meshy-draft-v23-'+n,loc)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:
 if t.name not in ('hit','down'): continue
 t.mute=False; scene.frame_set(12)
 for n,loc in views: render('meshy-pose-v23-'+t.name+'-'+n,loc)
 t.mute=True
