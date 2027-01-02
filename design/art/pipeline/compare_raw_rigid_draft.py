"""Compare raw glTF rigid torso positions with Blender source rest vertices."""
import bpy,sys,json,struct
from pathlib import Path
from mathutils import Matrix,Vector,Quaternion
from mathutils.kdtree import KDTree
src,glb,out=sys.argv[sys.argv.index('--')+1:]
bpy.ops.wm.open_mainfile(filepath=src);rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST';bpy.context.view_layer.update()
o=bpy.data.objects['torso'].evaluated_get(bpy.context.evaluated_depsgraph_get());m=o.to_mesh();v=[o.matrix_world@x.co for x in m.vertices];points=[Vector((p.x,p.z,-p.y)) for p in v];o.to_mesh_clear();tree=KDTree(len(points))
for i,p in enumerate(points):tree.insert(p,i)
tree.balance()
raw=Path(glb).read_bytes();jl=struct.unpack_from('<I',raw,12)[0];j=json.loads(raw[20:20+jl]);start=20+jl;bl=struct.unpack_from('<I',raw,start)[0];b=raw[start+8:start+8+bl];ns=j['nodes'];par={c:i for i,n in enumerate(ns) for c in n.get('children',[])}
def local(n):
 if 'matrix' in n:return Matrix([n['matrix'][i::4] for i in range(4)])
 t=Vector(n.get('translation',[0,0,0]));x,y,z,w=n.get('rotation',[0,0,0,1]);q=Quaternion((w,x,y,z));s=n.get('scale',[1,1,1]);return Matrix.Translation(t)@q.to_matrix().to_4x4()@Matrix.Diagonal((*s,1))
def world(i):return (world(par[i]) if i in par else Matrix.Identity(4))@local(ns[i])
i=next(i for i,n in enumerate(ns) if n.get('name')=='torso' and 'mesh' in n);transform=world(i);pts=[]
for p in j['meshes'][ns[i]['mesh']]['primitives']:
 a=j['accessors'][p['attributes']['POSITION']];assert a['componentType']==5126;view=j['bufferViews'][a['bufferView']];offset=view.get('byteOffset',0)+a.get('byteOffset',0);stride=view.get('byteStride',12)
 pts.extend(transform@Vector(struct.unpack_from('<3f',b,offset+k*stride)) for k in range(a['count']))
offsets=[p-tree.find(p)[0] for p in pts];res={'vertices':len(pts),'max_nearest_m':max(x.length for x in offsets),'mean_nearest_m':sum(x.length for x in offsets)/len(offsets)};Path(out).write_text(json.dumps(res,indent=2));print('RAW_RIGID_VS_SOURCE',res)
