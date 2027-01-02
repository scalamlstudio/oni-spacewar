"""Compare imported torso surfaces at three frames per clip; not Bevy rendering."""
import bpy,sys,json
from mathutils.kdtree import KDTree
paths=sys.argv[sys.argv.index('--')+1:]
def sample(path):
 bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
 bpy.ops.import_scene.gltf(filepath=path)
 rig=next(o for o in bpy.context.scene.objects if o.type=='ARMATURE')
 torso=next(o for o in bpy.context.scene.objects if o.type=='MESH' and o.name=='torso')
 tracks={t.name:t.strips[0].action for t in rig.animation_data.nla_tracks}
 for t in rig.animation_data.nla_tracks:t.mute=True
 rig.data.pose_position='POSE';out={}
 for clip in ('idle','fly','dash','fire','hit','down'):
  action=tracks[clip]; rig.animation_data.action=action
  a,b=action.frame_range
  for f in (a,(a+b)/2,b):
   frame=int(f);bpy.context.scene.frame_set(frame,subframe=f-frame);bpy.context.view_layer.update()
   e=torso.evaluated_get(bpy.context.evaluated_depsgraph_get()); m=e.to_mesh();out[(clip,f)]=[e.matrix_world@v.co for v in m.vertices];e.to_mesh_clear()
 return out
reference=sample(paths[0]);experiment=sample(paths[1]);results={}
for key,one in reference.items():
 two=experiment[key];tree=KDTree(len(one))
 for i,p in enumerate(one):tree.insert(p,i)
 tree.balance();ds=[tree.find(p)[2] for p in two]
 delta=[b-a for a,b in zip(one,two)]
 mean=sum(delta,delta[0]*0)/len(delta)
 results[str(key)]={'reference_vertices':len(one),'test_vertices':len(two),'max_nearest_m':max(ds),'mean_nearest_m':sum(ds)/len(ds),'indexed_mean_delta_m':list(mean),'indexed_max_residual_m':max((v-mean).length for v in delta)}

if len(paths)>2:
 with open(paths[2],'w') as out: json.dump(results,out,indent=2,sort_keys=True)
print('ANIMATED_TORSO_COMPARISON',json.dumps(results,sort_keys=True))
