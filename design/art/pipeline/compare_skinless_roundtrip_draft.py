"""Compare source rig and skinless GLB re-import in Blender at sampled poses."""
import bpy,sys,json
from pathlib import Path
from mathutils.kdtree import KDTree
src,glb,out=sys.argv[sys.argv.index('--')+1:]; clips=('idle','fly','dash','fire','hit','down'); names=('torso','thigh_L','shin_L','upper_arm_R','backpack')
def coords(o):
 d=bpy.context.evaluated_depsgraph_get(); e=o.evaluated_get(d);m=e.to_mesh();p=[e.matrix_world@v.co for v in m.vertices];e.to_mesh_clear();return p
def activate(objects,clip):
 for o in objects:
  if not o.animation_data:continue
  o.animation_data.action=None
  for t in o.animation_data.nla_tracks:t.mute=(t.name!=clip)
def capture(objects,meshmap,frames):
 result={}
 for clip in clips:
  activate(objects,clip)
  for f in frames[clip]:
   bpy.context.scene.frame_set(int(f),subframe=f-int(f));bpy.context.view_layer.update()
   result[(clip,f)]={n:coords(meshmap[n]) for n in names}
 return result
bpy.ops.wm.open_mainfile(filepath=src);rig=bpy.data.objects['MechRig'];rig.data.pose_position='POSE';frames={}
for t in rig.animation_data.nla_tracks:
 if t.name in clips:
  a=t.strips[0].action.frame_range;frames[t.name]=(a[0],(a[0]+a[1])/2,a[1])
ref=capture([rig],{n:bpy.data.objects[n] for n in names},frames)
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
bpy.ops.import_scene.gltf(filepath=glb)
objects=list(bpy.context.scene.objects);meshmap={}
for n in names:
 matches=[o for o in objects if o.type=='MESH' and (o.name==n or o.name.startswith(n+'.'))]
 if len(matches)!=1:raise RuntimeError((n,[o.name for o in matches]))
 meshmap[n]=matches[0]
test=capture(objects,meshmap,frames); results={}
for key,parts in ref.items():
 for n,srcpts in parts.items():
  tree=KDTree(len(srcpts))
  for i,p in enumerate(srcpts):tree.insert(p,i)
  tree.balance();ds=[tree.find(p)[2] for p in test[key][n]]
  results[str(key)+' '+n]={'max_nearest_m':max(ds),'mean_nearest_m':sum(ds)/len(ds),'source_vertices':len(srcpts),'imported_vertices':len(ds)}
Path(out).write_text(json.dumps(results,indent=2,sort_keys=True));print('SKINLESS_IMPORT sampled max nearest m',max(x['max_nearest_m'] for x in results.values()),'comparisons',len(results))
