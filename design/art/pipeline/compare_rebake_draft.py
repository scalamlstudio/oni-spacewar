"""Compare selected rigid mesh vertices in two GLBs at clip sample times.
Run with Blender --background --python this.py -- original.glb experiment.glb.
Does not verify socket semantics, morphs, normals, or visual quality.
"""
import sys,json,struct,bisect
from pathlib import Path
from mathutils import Matrix,Vector,Quaternion
class Asset:
 def __init__(self,path):
  b=Path(path).read_bytes(); n,t=struct.unpack_from('<II',b,12); self.j=json.loads(b[20:20+n]); l,t=struct.unpack_from('<II',b,20+n); self.bin=b[28+n:28+n+l]; self.nodes=self.j['nodes']; self.parents={c:i for i,n in enumerate(self.nodes) for c in n.get('children',[])}
 def vals(self,idx):
  a=self.j['accessors'][idx]; assert a['componentType']==5126; v=self.j['bufferViews'][a['bufferView']]; k={'SCALAR':1,'VEC3':3,'VEC4':4}[a['type']]; st=v.get('byteStride',4*k); start=v.get('byteOffset',0)+a.get('byteOffset',0); return [struct.unpack_from('<'+'f'*k,self.bin,start+i*st) for i in range(a['count'])]
 def matrix(self,d):
  if 'matrix' in d:return Matrix([d['matrix'][i::4] for i in range(4)])
  x,y,z,w=d.get('rotation',[0,0,0,1]);return Matrix.Translation(d.get('translation',[0,0,0])) @ Quaternion((w,x,y,z)).to_matrix().to_4x4() @ Matrix.Diagonal((*d.get('scale',[1,1,1]),1))
 def world(self,anim,t):
  props=[{k:n[k] for k in ('matrix','translation','rotation','scale') if k in n} for n in self.nodes]
  for c in anim['channels']:
   path=c['target']['path']
   if path=='weights':continue
   sam=anim['samplers'][c['sampler']]; ts=[x[0] for x in self.vals(sam['input'])]; rows=self.vals(sam['output']); k=max(0,min(len(ts)-1,bisect.bisect_right(ts,t)-1)); v=rows[k]
   if k<len(ts)-1 and sam.get('interpolation','LINEAR')=='LINEAR':
    u=max(0.0,min(1.0,(t-ts[k])/(ts[k+1]-ts[k]))); a,b=rows[k],rows[k+1]
    if path=='rotation':
     q=Quaternion((a[3],a[0],a[1],a[2])).slerp(Quaternion((b[3],b[0],b[1],b[2])),u); v=(q.x,q.y,q.z,q.w)
    else:v=tuple(x+(y-x)*u for x,y in zip(a,b))
   props[c['target']['node']][path]=v
  out={}
  def calc(i):
   if i not in out:out[i]=(calc(self.parents[i]) @ self.matrix(props[i])) if i in self.parents else self.matrix(props[i])
   return out[i]
  return [calc(i) for i in range(len(self.nodes))]
a,b=(Asset(p) for p in sys.argv[sys.argv.index('--')+1:]); names=['torso','thigh_L','shin_L','upper_arm_R','backpack']; worst=0; socketworst=0
for aa,bb in zip(a.j['animations'],b.j['animations']):
 assert aa['name']==bb['name']; duration=max(a.vals(s['input'])[-1][0] for s in aa['samplers']); maxerr=0
 for t in (0,duration*.125,duration*.5,duration*.875,duration):
  wa,wb=a.world(aa,t),b.world(bb,t)
  sa=next(i for i,n in enumerate(a.nodes) if n.get('name')=='backpack_mount'); sb=next(i for i,n in enumerate(b.nodes) if n.get('name')=='backpack_mount')
  socketworst=max(socketworst,max(abs(wa[sa][r][c]-wb[sb][r][c]) for r in range(4) for c in range(4)))
  for name in names:
   ia=next(i for i,n in enumerate(a.nodes) if n.get('name')==name and 'mesh' in n); ib=next(i for i,n in enumerate(b.nodes) if n.get('name')==name and 'mesh' in n)
   pa=a.j['meshes'][a.nodes[ia]['mesh']]['primitives']; pb=b.j['meshes'][b.nodes[ib]['mesh']]['primitives']
   for p,q in zip(pa,pb):
    va=a.vals(p['attributes']['POSITION']);vb=b.vals(q['attributes']['POSITION']); assert len(va)==len(vb)
    for k in (0,len(va)//2,len(va)-1):maxerr=max(maxerr,(wa[ia] @ Vector(va[k])-wb[ib] @ Vector(vb[k])).length)
 print(aa['name'],'max selected vertex error m',maxerr); worst=max(worst,maxerr)
print('max error',worst,'; selected vertices/times only; morphs not tested')
print('socket maximum matrix component difference',socketworst,'; selected times only')
assert worst<.002, 'rebaked animation does not match within 2 mm'
