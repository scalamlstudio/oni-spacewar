"""Compare rigid source torso to both GLB round trips in Blender rest pose."""
import bpy,sys,json
from mathutils.kdtree import KDTree
src,rigid,weighted,out=sys.argv[sys.argv.index('--')+1:]
def mesh_points(obj):
 d=bpy.context.evaluated_depsgraph_get();e=obj.evaluated_get(d);m=e.to_mesh();p=[e.matrix_world@v.co for v in m.vertices];e.to_mesh_clear();return p
bpy.ops.wm.open_mainfile(filepath=src)
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST';bpy.context.view_layer.update()
original=mesh_points(bpy.data.objects['torso']);tree=KDTree(len(original))
for i,p in enumerate(original):tree.insert(p,i)
tree.balance();results={}
for path in (rigid,weighted):
 bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
 bpy.ops.import_scene.gltf(filepath=path)
 for o in bpy.context.scene.objects:
  if o.type=='ARMATURE':o.data.pose_position='REST'
 bpy.context.view_layer.update();torso=next(o for o in bpy.context.scene.objects if o.type=='MESH' and (o.name=='torso' or o.name.startswith('torso.')));pts=mesh_points(torso)
 offsets=[p-tree.find(p)[0] for p in pts];mean=sum(offsets,offsets[0]*0)/len(offsets)
 results[path.split('/')[-1]]={'vertices':len(pts),'mean_offset_m':list(mean),'max_nearest_m':max(v.length for v in offsets),'mean_nearest_m':sum(v.length for v in offsets)/len(offsets),'max_offset_residual_m':max((v-mean).length for v in offsets)}
with open(out,'w') as f:json.dump(results,f,indent=2)
print('SOURCE_IMPORT_COMPARISON',json.dumps(results))
