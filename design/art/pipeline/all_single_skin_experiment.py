"""Diagnostic only: convert bone-parented body pieces to one-bone skins.

This changes the requested exported rigid-node representation and is not a
production asset. The backpack and its glow remain rigid socket children.
Usage: blender --background --python this.py -- source.blend output.glb
"""
import bpy,sys
src,dst=sys.argv[sys.argv.index('--')+1:]
bpy.ops.wm.open_mainfile(filepath=src);rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST';bpy.context.view_layer.update();converted=[]
for o in list(bpy.context.scene.objects):
 if o.type!='MESH' or o.parent!=rig or o.parent_type!='BONE':continue
 bone=o.parent_bone;world=o.matrix_world.copy();o.parent=rig;o.parent_type='OBJECT';o.parent_bone='';o.matrix_world=world
 o.vertex_groups.clear();g=o.vertex_groups.new(name=bone);g.add(list(range(len(o.data.vertices))),1.0,'REPLACE')
 mod=o.modifiers.new('one-bone diagnostic skin','ARMATURE');mod.object=rig;converted.append((o.name,bone))
bpy.context.view_layer.update();rig.data.pose_position='POSE'
bpy.ops.export_scene.gltf(filepath=dst,export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
print('CONVERTED',converted,'; diagnostic, not rigid production export')
