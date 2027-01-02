"""Render five rest views of a draft blend for concept comparison."""
import bpy, os, sys
args=sys.argv[sys.argv.index('--')+1:]
blend, out=args
bpy.ops.wm.open_mainfile(filepath=blend)
scene=bpy.context.scene
rig=bpy.data.objects['MechRig']
rig.data.pose_position='REST'
for track in rig.animation_data.nla_tracks: track.mute=True
scene.frame_set(1)
for ob in scene.objects:
    if ob.name.startswith('glow_overlay_'):
        keys=ob.data.shape_keys
        for track in keys.animation_data.nla_tracks: track.mute=True
        keys.key_blocks['powered_off'].value=0
bpy.context.view_layer.update()
for name,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
    scene.camera.location=loc
    scene.camera.rotation_euler=(-scene.camera.location).to_track_quat('-Z','Y').to_euler()
    scene.render.filepath=os.path.join(out,'mech-rigid-parts-v10-draft-'+name+'.png')
    bpy.ops.render.render(write_still=True)
