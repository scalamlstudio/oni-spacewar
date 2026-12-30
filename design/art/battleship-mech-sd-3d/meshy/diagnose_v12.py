import bpy
from collections import Counter
bpy.ops.wm.open_mainfile(filepath=__file__.replace('diagnose_v12.py','mech_default_meshy_draft_v12.blend'))
rig=bpy.data.objects['MechRig']
for t in rig.animation_data.nla_tracks: t.mute=t.name!='down'
bpy.context.scene.frame_set(12)
dep=bpy.context.evaluated_depsgraph_get()
for obj in rig.children:
 if obj.type!='MESH': continue
 ev=obj.evaluated_get(dep); mesh=ev.to_mesh(); src=obj.data
 if len(mesh.vertices)!=len(src.vertices): continue
 scores=[]
 for e in src.edges:
  a,b=e.vertices; l=(src.vertices[a].co-src.vertices[b].co).length
  if l<0.003: continue
  q=(mesh.vertices[a].co-mesh.vertices[b].co).length/l
  if q>1.5:
   scores.append((q,a,b))
 print('OBJECT',obj.name,'stretched_edges',len(scores))
 for q,a,b in sorted(scores,reverse=True)[:8]:
  
  for n in (a,b):
   v=src.vertices[n]
   print(' ',round(q,2),n,tuple(round(x,3) for x in (obj.matrix_world @ v.co)),[(obj.vertex_groups[g.group].name,round(g.weight,2)) for g in v.groups])
 ev.to_mesh_clear()
