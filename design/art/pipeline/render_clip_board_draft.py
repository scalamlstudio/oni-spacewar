"""Render all six named clips, front and back, at a representative frame."""
import bpy, os, sys
blend,out=sys.argv[sys.argv.index('--')+1:]
bpy.ops.wm.open_mainfile(filepath=blend)
scene=bpy.context.scene; rig=bpy.data.objects['MechRig']; rig.data.pose_position='POSE'
overlays=[o for o in scene.objects if o.name in ('Visor','glow_overlay_backpack')]
for rig_track in rig.animation_data.nla_tracks:
    for track in rig.animation_data.nla_tracks: track.mute=track != rig_track
    for ob in overlays:
        for track in ob.data.shape_keys.animation_data.nla_tracks: track.mute=track.name != rig_track.name
    scene.frame_set(48 if rig_track.name=='down' else 6 if rig_track.name=='hit' else 12)
    bpy.context.view_layer.update()
    for view,loc in [('front',(0,-8,.15)),('back',(0,8,.15))]:
        scene.camera.location=loc
        scene.camera.rotation_euler=(-scene.camera.location).to_track_quat('-Z','Y').to_euler()
        scene.render.filepath=os.path.join(out,'clip-v6-draft-'+rig_track.name+'-'+view+'.png')
        bpy.ops.render.render(write_still=True)
