import bpy, os
from mathutils import Vector, kdtree
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v32.blend'))
o=bpy.data.objects['Full hip skirt']; kd=kdtree.KDTree(len(o.data.vertices))
for v in o.data.vertices: kd.insert(v.co,v.index)
kd.balance(); bad=0; maxerr=0.; normerr=0.
def weights(v): return {o.vertex_groups[g.group].name:g.weight for g in v.groups}
for v in o.data.vertices:
 _,i,d=kd.find(Vector((-v.co.x,v.co.y,v.co.z)))
 a=weights(v); b=weights(o.data.vertices[i]); total=sum(a.get(n,0.) for n in ('root','torso','head','arm.L','arm.R','leg.L','leg.R'))
 normerr=max(normerr,abs(total-1))
 for name,mirror in (('root','root'),('leg.L','leg.R'),('leg.R','leg.L')):
  e=abs(a.get(name,0.)-b.get(mirror,0.)); maxerr=max(maxerr,e)
  if d>.005 or e>.01: bad+=1; break
print('SKIRT_WEIGHT_SYMMETRY_MISMATCH',bad,'MAX_ERROR',maxerr,'NORMALIZATION_ERROR',normerr)
