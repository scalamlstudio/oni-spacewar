import bpy, os
from mathutils import Vector
here=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(here,'mech.blend'))
scene=bpy.context.scene
cam=scene.camera; cam.location=(5,6,4.5)
cam.rotation_euler=(Vector((0,0,1.27))-cam.location).to_track_quat('-Z','Y').to_euler()
scene.render.resolution_x=scene.render.resolution_y=400
rig=bpy.data.objects['MechRig']
for name,frame in [('fly',13),('dash',5),('fire',4),('hit',4),('down',20)]:
    rig.animation_data.action=bpy.data.actions[name]; scene.frame_set(frame)
    scene.render.filepath=os.path.join(here,'pose-'+name+'-v1.png'); bpy.ops.render.render(write_still=True)
