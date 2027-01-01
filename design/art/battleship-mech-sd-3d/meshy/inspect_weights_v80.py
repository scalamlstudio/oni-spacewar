import bpy,os,collections,bmesh
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v79.blend'))
for name in ('Leg L','Leg R'):
 o=bpy.data.objects[name]; print(name,'modifiers',[(m.name,m.type,getattr(m,'vertex_group','')) for m in o.modifiers]);stats=collections.Counter()
 for v in o.data.vertices:
  if v.co.z < -1.34:
   weights=tuple((o.vertex_groups[g.group].name,round(g.weight,2)) for g in v.groups if g.weight>0.01)
   stats[weights]+=1
 print('FOOT WEIGHTS',stats.most_common(15))
 bm=bmesh.new();bm.from_mesh(o.data); print('edges',len(bm.edges),'nonmanifold',sum(not e.is_manifold for e in bm.edges));bm.free()
