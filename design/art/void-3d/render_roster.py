"""Render a normalized-size lineup of the exported exploratory GLBs."""
import bpy, os
from mathutils import Vector

out = os.path.dirname(os.path.abspath(__file__))
names = ('swarmer', 'spitter', 'lancer', 'bloater', 'brood', 'warden', 'hunter', 'gold_warden', 'elite_aura')
bpy.ops.object.select_all(action='SELECT')
bpy.ops.object.delete(use_global=False)
for index, name in enumerate(names):
    before = set(bpy.context.scene.objects)
    bpy.ops.import_scene.gltf(filepath=os.path.join(out, name + '.glb'))
    imported = set(bpy.context.scene.objects) - before
    roots = [o for o in imported if o.parent is None]
    for o in imported:
        if o.animation_data:
            o.animation_data_clear()
    bpy.context.view_layer.update()
    vertices = [o.matrix_world @ v.co for o in imported if o.type == 'MESH' for v in o.data.vertices]
    radius = max(v.length for v in vertices)
    bpy.ops.object.empty_add()
    group = bpy.context.object
    group.name = 'lineup_' + name
    for root in roots:
        root.parent = group
    group.scale = (1 / radius,) * 3
    group.location = ((index % 3 - 1) * 2.8, (1 - index // 3) * 2.8, 0)

scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.samples = 16
scene.render.resolution_x = 1200
scene.render.resolution_y = 1200
scene.render.resolution_percentage = 100
scene.render.film_transparent = True
scene.render.image_settings.file_format = 'PNG'
scene.render.image_settings.color_mode = 'RGBA'
scene.world.color = (.18, .18, .18)
for loc, energy, size in (((-4, -5, 10), 1800, 8), ((4, 4, 8), 1500, 7)):
    bpy.ops.object.light_add(type='AREA', location=loc)
    lamp = bpy.context.object
    lamp.data.energy = energy
    lamp.data.shape = 'DISK'
    lamp.data.size = size
    lamp.rotation_euler = (-lamp.location).to_track_quat('-Z', 'Y').to_euler()
bpy.ops.object.camera_add(location=(0, -8, 18))
camera = bpy.context.object
camera.rotation_euler = (-camera.location).to_track_quat('-Z', 'Y').to_euler()
camera.data.type = 'ORTHO'
camera.data.ortho_scale = 9.2
scene.camera = camera
scene.render.filepath = os.path.join(out, 'roster-lineup-v1.png')
bpy.ops.render.render(write_still=True)
