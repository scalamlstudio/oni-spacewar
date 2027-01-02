"""Experimental GLB rest-space rebake; not a production export.

Run under Blender Python with input and output after --. Transformed rest
meshes become global-space geometry while animated bones receive compensating
TRS tracks. Optional --preserve-socket retains the mount basis; no variant
is production-ready. --strip-skin removes the original unused skin.
"""
import bpy, json, struct, sys, bisect
from pathlib import Path
from mathutils import Matrix, Vector, Quaternion
src,dst,*options=sys.argv[sys.argv.index('--')+1:]
raw=Path(src).read_bytes(); jl,jt=struct.unpack_from('<II',raw,12); assert jt==0x4e4f534a
j=json.loads(raw[20:20+jl]); off=20+jl; bl,bt=struct.unpack_from('<II',raw,off); assert bt==0x004e4942
binary=bytearray(raw[off+8:off+8+bl]); nodes=j['nodes']; parents={c:i for i,n in enumerate(nodes) for c in n.get('children',[])}
N={'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4,'MAT4':16}
def values(idx):
 a=j['accessors'][idx]; assert a['componentType']==5126 and not a.get('sparse'); v=j['bufferViews'][a['bufferView']]; count=N[a['type']]; stride=v.get('byteStride',count*4); start=v.get('byteOffset',0)+a.get('byteOffset',0)
 return [struct.unpack_from('<'+'f'*count,binary,start+i*stride) for i in range(a['count'])]
def add(rows,typ,bounds=False):
 while len(binary)%4: binary.append(0)
 offset=len(binary); k=N[typ]
 for row in rows: binary.extend(struct.pack('<'+'f'*k,*row))
 view=len(j['bufferViews']); j['bufferViews'].append({'buffer':0,'byteOffset':offset,'byteLength':len(binary)-offset})
 a={'bufferView':view,'componentType':5126,'count':len(rows),'type':typ}
 if bounds: a.update(min=[min(r[i] for r in rows) for i in range(k)],max=[max(r[i] for r in rows) for i in range(k)])
 j['accessors'].append(a); return len(j['accessors'])-1
def trs(n):
 if 'matrix' in n: return Matrix([n['matrix'][i::4] for i in range(4)])
 t=Vector(n.get('translation',[0,0,0])); x,y,z,w=n.get('rotation',[0,0,0,1]); q=Quaternion((w,x,y,z)); s=n.get('scale',[1,1,1]); return Matrix.Translation(t) @ q.to_matrix().to_4x4() @ Matrix.Diagonal((*s,1))
def globals_for(local):
 out={}
 def glob(i):
  if i not in out: out[i]=(glob(parents[i]) @ local[i]) if i in parents else local[i]
  return out[i]
 return [glob(i) for i in range(len(nodes))]
restlocal=[trs(n) for n in nodes]; rest=globals_for(restlocal)
# Optional socket basis preserves the mount's original rest transform. This
# makes swaps meaningful but knowingly fails the current identity-only checker.
mount=next(i for i,n in enumerate(nodes) if n.get('name')=='backpack_mount')
def beneath_mount(i):
 while True:
  if i==mount:return True
  if i not in parents:return False
  i=parents[i]
socket_basis=rest[mount] if '--preserve-socket' in options else Matrix.Identity(4)
basis=[socket_basis if beneath_mount(i) else Matrix.Identity(4) for i in range(len(nodes))]
# Meshes in this draft are unique to nodes and are not skinned.
meshnodes=[(i,n['mesh']) for i,n in enumerate(nodes) if 'mesh' in n]
assert len(meshnodes)==len({m for _,m in meshnodes}) and all('skin' not in nodes[i] for i,_ in meshnodes)
for i,mi in meshnodes:
 m=basis[i].inverted() @ rest[i]; normal=m.to_3x3().inverted().transposed(); linear=m.to_3x3()
 for p in j['meshes'][mi]['primitives']:
  attrs=p['attributes']; positions=[tuple(m @ Vector(v)) for v in values(attrs['POSITION'])]; attrs['POSITION']=add(positions,'VEC3',True)
  if 'NORMAL' in attrs: attrs['NORMAL']=add([tuple((normal @ Vector(v)).normalized()) for v in values(attrs['NORMAL'])],'VEC3')
  for target in p.get('targets',[]):
   if 'POSITION' in target: target['POSITION']=add([tuple(linear @ Vector(v)) for v in values(target['POSITION'])],'VEC3')
   if 'NORMAL' in target: target['NORMAL']=add([tuple(normal @ Vector(v)) for v in values(target['NORMAL'])],'VEC3')
# Interpolate source bone curves at the union of exported key times.
def sample(times,rows,t,mode,path):
 k=max(0,min(len(times)-1,bisect.bisect_right(times,t)-1))
 if k==len(times)-1 or mode=='STEP': return rows[k]
 u=(t-times[k])/(times[k+1]-times[k])
 if path=='rotation':
  a=rows[k]; b=rows[k+1]; q=Quaternion((a[3],a[0],a[1],a[2])).slerp(Quaternion((b[3],b[0],b[1],b[2])),u); return (q.x,q.y,q.z,q.w)
 return tuple(a+(b-a)*u for a,b in zip(rows[k],rows[k+1]))
for anim in j['animations']:
 curves={}; weight_channels=[]; alltimes=set()
 for c in anim['channels']:
  path=c['target']['path']; sampler=anim['samplers'][c['sampler']]
  if path=='weights': weight_channels.append((c,sampler)); continue
  assert path in ('translation','rotation','scale') and sampler.get('interpolation','LINEAR') in ('STEP','LINEAR')
  ts=[x[0] for x in values(sampler['input'])]; rows=values(sampler['output']); curves[(c['target']['node'],path)]=(ts,rows,sampler.get('interpolation','LINEAR'))
  alltimes.update(ts)
 times=sorted(alltimes); target_nodes=sorted({i for i,p in curves}); tracks={i:{p:[] for p in ('translation','rotation','scale')} for i in target_nodes}
 for t in times:
  local=[]
  for i,n in enumerate(nodes):
   if not any((i,p) in curves for p in ('translation','rotation','scale')): local.append(restlocal[i]); continue
   d={p:sample(*curves[(i,p)][:2],t,curves[(i,p)][2],p) if (i,p) in curves else n.get(p,default) for p,default in [('translation',[0,0,0]),('rotation',[0,0,0,1]),('scale',[1,1,1])]}
   local.append(trs(d))
  world=globals_for(local); delta=[world[i] @ rest[i].inverted() for i in range(len(nodes))]
  for i in target_nodes:
   relative=(delta[parents[i]].inverted() @ delta[i]) if i in parents else delta[i]
   loc,rot,scale=relative.decompose(); tracks[i]['translation'].append(tuple(loc)); tracks[i]['rotation'].append((rot.x,rot.y,rot.z,rot.w)); tracks[i]['scale'].append(tuple(scale))
 timeidx=add([(t,) for t in times],'SCALAR',True); samplers=[]; channels=[]
 for i in target_nodes:
  for path,typ in [('translation','VEC3'),('rotation','VEC4'),('scale','VEC3')]:
   samplers.append({'input':timeidx,'output':add(tracks[i][path],typ),'interpolation':'LINEAR'}); channels.append({'sampler':len(samplers)-1,'target':{'node':i,'path':path}})
 for c,s in weight_channels:
  samplers.append(s); channels.append({'sampler':len(samplers)-1,'target':c['target']})
 anim['samplers']=samplers; anim['channels']=channels
 print(anim['name'],len(times),'sample times',len(target_nodes),'animated nodes')
# No mesh uses this source skin; retaining it makes some importers re-rig
# the transformed node graph a second time. The experiment keeps named
# hierarchy nodes but no longer imports as a Blender armature.
if '--strip-skin' in options: j.pop('skins',None)
for n in nodes:
 for k in ('matrix','translation','rotation','scale'): n.pop(k,None)
if '--preserve-socket' in options:
 loc,rot,scale=socket_basis.decompose()
 nodes[mount]['translation']=list(loc);nodes[mount]['rotation']=[rot.x,rot.y,rot.z,rot.w];nodes[mount]['scale']=list(scale)
while len(binary)%4: binary.append(0)
j['buffers'][0]['byteLength']=len(binary)
js=json.dumps(j,separators=(',',':')).encode(); js+=b' '*((-len(js))%4)
output=struct.pack('<III',0x46546c67,2,12+8+len(js)+8+len(binary))+struct.pack('<II',len(js),0x4e4f534a)+js+struct.pack('<II',len(binary),0x004e4942)+binary
Path(dst).write_bytes(output)
print('EXPERIMENT:', 'socket rest basis retained' if '--preserve-socket' in options else 'socket origin reset', '; not production')
