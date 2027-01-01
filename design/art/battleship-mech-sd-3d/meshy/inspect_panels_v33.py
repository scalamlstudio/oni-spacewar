import bpy,bmesh,os
from collections import Counter
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v32.blend'))
for name in ('Left gauntlet','Right gauntlet','mesh_node'):
 o=bpy.data.objects[name]; bm=bmesh.new(); bm.from_mesh(o.data); bm.normal_update()
 def eligible(v):
  q=o.matrix_world@v.co; x=abs(q.x)
  if 'gauntlet' in name: return .68<x<1.08 and -.55<q.z<-.14 and q.y<-.49
  return .26<x<.67 and -1.27<q.z<-.91 and q.y<-.48
 fs={f for f in bm.faces if sum(eligible(v) for v in f.verts)>=max(1,len(f.verts)-1) and f.normal.y<-.20}
 edges=[e for e in bm.edges if len(e.link_faces)==2 and all(f in fs for f in e.link_faces)]
 print(name,'verts',len(bm.verts),'faces',len(bm.faces),'selected faces',len(fs),'internal edges',len(edges),'face sizes',Counter(len(f.verts) for f in fs))
 todo=set(fs); sizes=[]; comps=[]
 while todo:
  stack=[todo.pop()]; n=0; comp=set()
  while stack:
   f=stack.pop(); n+=1; comp.add(f)
   for e in f.edges:
    for g in e.link_faces:
     if g in todo: todo.remove(g); stack.append(g)
  sizes.append(n); comps.append(comp)
 print('COMPONENT_FACE_COUNTS',sorted(sizes,reverse=True)[:10])
 for comp in sorted(comps,key=len,reverse=True)[:2]:
  vs={v for f in comp for v in f.verts}; es={e for f in comp for e in f.edges}
  boundary=[e for e in es if sum(f in comp for f in e.link_faces)==1]
  print('PATCH',len(comp),'verts',len(vs),'edges',len(es),'boundary',len(boundary),'euler',len(vs)-len(es)+len(comp))
 bm.free()
