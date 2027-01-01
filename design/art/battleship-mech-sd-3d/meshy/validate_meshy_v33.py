import json, struct, math
from pathlib import Path
p=Path(__file__).with_name('mech_default_meshy_draft_v33.glb')
b=p.read_bytes(); size=struct.unpack_from('<I',b,12)[0]; doc=json.loads(b[20:20+size]); data=20+size+8
points=[]
for mesh in doc['meshes']:
 for prim in mesh['primitives']:
  a=doc['accessors'][prim['attributes']['POSITION']]; view=doc['bufferViews'][a['bufferView']];stride=view.get('byteStride',12);offset=data+view.get('byteOffset',0)+a.get('byteOffset',0)
  points += [struct.unpack_from('<fff',b,offset+i*stride) for i in range(a['count'])]
tol=.005
bucket={}
def key(p): return tuple(math.floor(x/tol) for x in p)
for p in points:bucket.setdefault(key(p),[]).append(p)
missing=0; worst=0
for p in points:
 q=(-p[0],p[1],p[2]);k=key(q); best=math.inf
 for dx in (-1,0,1):
  for dy in (-1,0,1):
   for dz in (-1,0,1):
    for z in bucket.get((k[0]+dx,k[1]+dy,k[2]+dz),[]):best=min(best,math.dist(q,z))
 if best>tol: missing+=1
 if math.isfinite(best): worst=max(worst,best)
print('vertices',len(points),'without mirrored vertex within 5mm',missing,'largest nearby discrepancy',worst)
print('height',max(p[1] for p in points)-min(p[1] for p in points),'bounds',[(min(p[i] for p in points),max(p[i] for p in points)) for i in range(3)])
print('clips',[x['name'] for x in doc['animations']],'materials',[x['name'] for x in doc['materials']],'skins',len(doc.get('skins',[])))
print('triangles',sum(doc['accessors'][p['indices']]['count']//3 for m in doc['meshes'] for p in m['primitives']))
for n in doc['nodes']:
 if n.get('name') in ('V visor draft','Backpack'):
  a=doc['accessors'][doc['meshes'][n['mesh']]['primitives'][0]['attributes']['POSITION']]
  print(n['name'],'glTF position bounds',a['min'],a['max'])

print("rest radius",max(math.sqrt(sum(x*x for x in q)) for q in points))
