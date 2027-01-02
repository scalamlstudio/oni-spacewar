import bpy,sys
bpy.ops.wm.open_mainfile(filepath=sys.argv[-1])
rig=bpy.data.objects['MechRig'];torso=bpy.data.objects['torso'];s=bpy.context.scene
rig.data.pose_position='REST';bpy.context.view_layer.update()
copy=torso.copy();copy.data=torso.data.copy();bpy.context.collection.objects.link(copy)
world=copy.matrix_world.copy();copy.parent=rig;copy.parent_type='OBJECT';copy.parent_bone='';copy.matrix_world=world
copy.vertex_groups.clear();vg=copy.vertex_groups.new(name='torso');vg.add(list(range(len(copy.data.vertices))),1,'REPLACE');mod=copy.modifiers.new('weight test','ARMATURE');mod.object=rig
for t in rig.animation_data.nla_tracks:t.mute=(t.name!='hit')
print('GROUPS',[(g.name,g.index) for g in copy.vertex_groups]);print('MODIFIERS',[(m.name,m.type) for m in copy.modifiers]);rig.data.pose_position='POSE'
def points(o):
 e=o.evaluated_get(bpy.context.evaluated_depsgraph_get());m=e.to_mesh();p=[e.matrix_world@v.co for v in m.vertices];e.to_mesh_clear();return p
rig.data.pose_position='REST';bpy.context.view_layer.update();a=points(torso);b=points(copy);ds=[(u-v).length for u,v in zip(a,b)];print('SOURCE_REST',max(ds),sum(ds)/len(ds));rig.data.pose_position='POSE'
for frame in (1,6,11):
 s.frame_set(frame);bpy.context.view_layer.update();a=points(torso);b=points(copy);ds=[(u-v).length for u,v in zip(a,b)];print('SOURCE_COMPARE',frame,len(a),len(b),max(ds),sum(ds)/len(ds))
