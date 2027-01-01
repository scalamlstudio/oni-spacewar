import bpy, math, os
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v35.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for track in rig.animation_data.nla_tracks: track.mute=True
bpy.context.scene.frame_set(1); bpy.context.view_layer.update()
body=bpy.data.objects['mesh_node']; pack=bpy.data.objects['backpack']; mount=bpy.data.objects['backpack_mount']
# Pull the narrow, spike-like rear extrusion back into a shallow back plate.
# Fade at its perimeter to retain the adjoining shell and bilateral symmetry.
def smooth(a,b,x):
 t=max(0,min(1,(x-a)/(b-a))); return t*t*(3-2*t)
count=0
for v in body.data.vertices:
 q=body.matrix_world@v.co
 fade=smooth(-.10,.13,q.z)*(1-smooth(.57,.78,q.z))*(1-smooth(.18,.36,abs(q.x)))
 if q.y>.11 and fade>0:
  q.y-=max(0,q.y-.11)*fade; v.co=body.matrix_world.inverted()@q; count+=1
body.data.update(); bpy.context.view_layer.update()
# Find the new surface and put the mounting plane just inside it.
hit, pt, no, fi=body.ray_cast(body.matrix_world.inverted()@Vector((0,2,.30)),body.matrix_world.inverted().to_3x3()@Vector((0,-1,0)))
assert hit
contact=body.matrix_world@pt; contact.y-=.003
mw=mount.matrix_world.copy(); mw.translation=contact; mount.matrix_world=mw
bpy.context.view_layer.update()
print('RESHAPED',count,'CONTACT',tuple(contact),'PACK LOCAL',tuple(pack.location))
assert pack.parent==mount and mount.parent_bone=='torso' and pack.location.length<1e-4
assert any(m and m.name=='glow' for m in pack.data.materials)
rig.data.pose_position='POSE'
for track in rig.animation_data.nla_tracks: track.mute=False
bpy.ops.object.select_all(action='DESELECT')
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v36.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v36.blend'))
scene=bpy.context.scene; cam=scene.camera
for track in rig.animation_data.nla_tracks: track.mute=True
rig.data.pose_position='REST'; scene.frame_set(1)
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]: render('meshy-draft-v36-'+n,loc)
# A marker projected along the side camera axis identifies the empty's screen position.
pack.hide_render=True
bpy.ops.mesh.primitive_uv_sphere_add(segments=16,ring_count=8,radius=.035,location=(1.3,contact.y,contact.z))
marker=bpy.context.object; marker.name='render-only projected socket indicator'
mat=bpy.data.materials.new('socket indicator'); mat.diffuse_color=(1,.08,.01,1); marker.data.materials.append(mat)
render('meshy-draft-v36-socket-side',(8,0,.15))
