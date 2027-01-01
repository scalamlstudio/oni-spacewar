import bpy, os
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v34.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks: t.mute=True
bpy.context.scene.frame_set(1)
bpy.context.view_layer.update()
body=bpy.data.objects['mesh_node']
# Find the rear surface directly behind the centre of the pack.
origin=Vector((0,2,.30)); direction=Vector((0,-1,0))
hit,point,normal,face=body.ray_cast(body.matrix_world.inverted()@origin,body.matrix_world.inverted().to_3x3()@direction)
assert hit, 'No rear armour surface at pack contact'
contact=body.matrix_world@point
print('CONTACT',tuple(contact))
parts=[o for o in bpy.context.scene.objects if o.type=='MESH' and o.name.startswith(('Backpack','Thruster'))]
pack=bpy.data.objects['Backpack']; old_front=min((pack.matrix_world@v.co).y for v in pack.data.vertices)
# Sink the contact face 5mm into the slightly curved armour to avoid a visible seam.
shift=-.12
for o in parts:
 for m in list(o.modifiers):
  if m.type=='ARMATURE': o.modifiers.remove(m)
 o.location.y+=shift
bpy.context.view_layer.update()
bpy.ops.object.select_all(action='DESELECT')
for o in parts: o.select_set(True)
bpy.context.view_layer.objects.active=pack
bpy.ops.object.join(); pack.name='backpack'
# Place both socket and mesh origin on the contact face; preserve world geometry.
contact.y=old_front+shift
bpy.context.scene.cursor.location=contact
bpy.ops.object.origin_set(type='ORIGIN_CURSOR')
mount=bpy.data.objects.new('backpack_mount',None); bpy.context.collection.objects.link(mount)
mount.empty_display_type='SPHERE'; mount.empty_display_size=.045
mount.matrix_world.translation=contact
world=mount.matrix_world.copy(); mount.parent=rig; mount.parent_type='BONE'; mount.parent_bone='torso'; mount.matrix_world=world
world=pack.matrix_world.copy(); pack.parent=mount; pack.matrix_world=world
bpy.context.view_layer.update()
print('MOUNT',tuple(mount.matrix_world.translation),'PACK_LOCAL',tuple(pack.location),'MATERIALS',[m.name for m in pack.data.materials])
assert pack.parent==mount and mount.parent_bone=='torso' and pack.location.length<1e-5
assert any(m and m.name=='glow' for m in pack.data.materials)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks: t.mute=False
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for o in bpy.context.scene.objects:
 if o.parent==rig or o.parent==mount: o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v35.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v35.blend'))
scene=bpy.context.scene; cam=scene.camera
for t in rig.animation_data.nla_tracks: t.mute=True
scene.frame_set(1); rig.data.pose_position='REST'
def render(name,loc):
 cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(p,name+'.png'); bpy.ops.render.render(write_still=True)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]: render('meshy-draft-v35-'+n,loc)
# The socket is an empty and cannot render; show a small temporary indicator
# at its exact position and hide the near arm to reveal the back contact.
pack.hide_render=True
for name in ('Left gauntlet','Elbow sleeve.L'): bpy.data.objects[name].hide_render=True
bpy.ops.mesh.primitive_uv_sphere_add(segments=16,ring_count=8,radius=.035,location=contact)
marker=bpy.context.object; marker.name='render-only socket marker'
mat=bpy.data.materials.new('socket marker'); mat.diffuse_color=(1,.12,.03,1); marker.data.materials.append(mat)
render('meshy-draft-v35-socket-side',(8,0,.15))
