"""Test one genuinely weighted torso; experimental, not the rigid-part deliverable.

Usage: blender --background --python single_skin_experiment.py -- input.blend output.glb
The torso is assigned wholly to one bone and given a real armature modifier;
all other pieces and the backpack socket remain as in the source. This deliberately
changes the requested rigid-parent representation and cannot be used as final art.
"""
import bpy, sys
src,dst=sys.argv[sys.argv.index('--')+1:]
bpy.ops.wm.open_mainfile(filepath=src)
rig=bpy.data.objects['MechRig']; torso=bpy.data.objects['torso']
rig.data.pose_position='REST'; bpy.context.view_layer.update()
world=torso.matrix_world.copy()
torso.parent=rig; torso.parent_type='OBJECT'; torso.parent_bone=''; torso.matrix_world=world
# Remove source weights before creating the one intended joint influence.
torso.vertex_groups.clear()
vg=torso.vertex_groups.new(name='torso'); vg.add(list(range(len(torso.data.vertices))),1.0,'REPLACE')
mod=torso.modifiers.new('experimental single-bone skin','ARMATURE'); mod.object=rig
bpy.context.view_layer.update();rig.data.pose_position='POSE'
bpy.ops.export_scene.gltf(filepath=dst,export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
print('EXPERIMENT: torso has actual single-bone weights; not a production export')
