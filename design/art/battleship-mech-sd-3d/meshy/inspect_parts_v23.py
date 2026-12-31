import bpy, bmesh, os
from collections import Counter
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v22.blend'))
for name in ('mesh_node','Full hip skirt','Left gauntlet','Right gauntlet'):
 o=bpy.data.objects[name]; bm=bmesh.new(); bm.from_mesh(o.data); bm.verts.ensure_lookup_table(); unseen=set(bm.verts); parts=[]
 while unseen:
  s=unseen.pop(); stack=[s]; vs=[s]
  while stack:
   for e in stack.pop().link_edges:
    for v in e.verts:
     if v in unseen: unseen.remove(v); stack.append(v); vs.append(v)
  parts.append(vs)
 print('OBJECT',name,'components',len(parts))
 for vs in sorted(parts,key=len,reverse=True)[:20]:
  pts=[o.matrix_world@v.co for v in vs]; w=Counter()
  for v in vs:
   for g in o.data.vertices[v.index].groups: w[o.vertex_groups[g.group].name]+=g.weight
  print('COMP',len(vs),'bounds',[(round(min(q[i] for q in pts),3),round(max(q[i] for q in pts),3)) for i in range(3)],'weights',[(k,round(a/len(vs),2)) for k,a in w.most_common(3)])
 bm.free()
