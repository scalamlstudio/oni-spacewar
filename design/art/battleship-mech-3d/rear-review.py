import bpy, os
from mathutils import Vector

here = os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(here, 'mech.blend'))
scene = bpy.context.scene
camera = scene.camera
camera.location = (0, 6, 4.5)
camera.rotation_euler = (Vector((0, 0, 1.27)) - camera.location).to_track_quat('-Z', 'Y').to_euler()
scene.render.resolution_x = scene.render.resolution_y = 640
scene.render.filepath = os.path.join(here, 'rear-glow-v2.png')
bpy.ops.render.render(write_still=True)
