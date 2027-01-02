"""Compare imported torso rest surfaces, not animated poses or the socket."""
import bpy, sys
from mathutils.kdtree import KDTree
paths=sys.argv[sys.argv.index('--')+1:]
def load(path):
 bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
 bpy.ops.import_scene.gltf(filepath=path)
 bpy.context.scene.frame_set(1)
 for o in bpy.context.scene.objects:
  if o.type=='ARMATURE': o.data.pose_position='REST'
 bpy.context.view_layer.update(); d=bpy.context.evaluated_depsgraph_get()
 candidates=[o for o in bpy.context.scene.objects if o.type=='MESH' and (o.name=='torso' or o.name.startswith('torso.'))]
 if len(candidates)!=1: raise RuntimeError('torso candidates '+str([o.name for o in candidates]))
 e=candidates[0].evaluated_get(d); m=e.to_mesh(); pts=[e.matrix_world@v.co for v in m.vertices];e.to_mesh_clear();return pts
first=load(paths[0]); second=load(paths[1]); tree=KDTree(len(first))
for i,p in enumerate(first):tree.insert(p,i)
tree.balance(); ds=[tree.find(p)[2] for p in second]
print('TORSO REST vertices',len(first),len(second),'max nearest m',max(ds),'mean',sum(ds)/len(ds))
