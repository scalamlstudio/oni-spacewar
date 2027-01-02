"""Compare the GLB backpack mount's rest-space origin; run under Blender."""
import sys,json,struct
from pathlib import Path
from mathutils import Matrix,Quaternion
for filename in sys.argv[sys.argv.index('--')+1:]:
 b=Path(filename).read_bytes(); n,_=struct.unpack_from('<II',b,12);j=json.loads(b[20:20+n]); nodes=j['nodes'];parent={c:i for i,v in enumerate(nodes) for c in v.get('children',[])}
 def local(d):
  if 'matrix' in d:return Matrix([d['matrix'][i::4] for i in range(4)])
  x,y,z,w=d.get('rotation',[0,0,0,1]);return Matrix.Translation(d.get('translation',[0,0,0])) @ Quaternion((w,x,y,z)).to_matrix().to_4x4() @ Matrix.Diagonal((*d.get('scale',[1,1,1]),1))
 def world(i):return world(parent[i]) @ local(nodes[i]) if i in parent else local(nodes[i])
 i=next(i for i,n in enumerate(nodes) if n.get('name')=='backpack_mount')
 print(Path(filename).name,'backpack_mount rest origin',tuple(round(x,6) for x in world(i).translation))
