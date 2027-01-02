"""Draft source inventory for the mech pipeline. Run in headless Blender.

This is an audit stage only: it does not yet cut, rig, animate or export.
"""
import bpy
import json
import os
import sys
import tomllib

args = sys.argv[sys.argv.index('--') + 1:]
if len(args) != 2:
    raise SystemExit('Usage: blender --background --factory-startup --python mech_pipeline.py -- SETTINGS REPO_ROOT')
settings_path, root = args
with open(settings_path, 'rb') as f:
    settings = tomllib.load(f)
bpy.ops.wm.open_mainfile(filepath=os.path.join(root, settings['source']))
rig = bpy.data.objects[settings['rig']]
rig.data.pose_position = 'REST'
if rig.animation_data:
    for track in rig.animation_data.nla_tracks:
        track.mute = True
bpy.context.scene.frame_set(1)
objects = []
for obj in bpy.context.scene.objects:
    if obj.type != 'MESH':
        continue
    obj.data.calc_loop_triangles()
    objects.append({'name': obj.name, 'triangles': len(obj.data.loop_triangles),
                    'parent': obj.parent.name if obj.parent else None,
                    'groups': [g.name for g in obj.vertex_groups],
                    'materials': [m.name if m else None for m in obj.data.materials]})
report = {'source': settings['source'], 'mirror_axis': settings['mirror_axis'],
          'bones': [{'name': b.name, 'parent': b.parent.name if b.parent else None,
                     'head': list(b.head_local), 'tail': list(b.tail_local)} for b in rig.data.bones],
          'objects': objects, 'total_triangles': sum(o['triangles'] for o in objects),
          'clips': [t.name for t in rig.animation_data.nla_tracks] if rig.animation_data else []}
out = os.path.join(root, 'design/art/pipeline/default-source-audit-draft.json')
with open(out, 'w') as f:
    json.dump(report, f, indent=2)
    f.write('\n')
scene = bpy.context.scene
cam = scene.camera
for name, loc in [('front', (0,-8,.15)), ('back', (0,8,.15))]:
    cam.location = loc
    cam.rotation_euler = (-cam.location).to_track_quat('-Z','Y').to_euler()
    scene.render.filepath = os.path.join(root, 'design/art/pipeline/default-source-draft-' + name + '.png')
    bpy.ops.render.render(write_still=True)
print('SOURCE AUDIT:', out, 'triangles:', report['total_triangles'])
