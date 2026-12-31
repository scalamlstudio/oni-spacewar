import bpy, os
from mathutils import Vector, kdtree
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v24.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
pts=[]
for o in rig.children:
 if o.type=='MESH':
  for v in o.data.vertices: pts.append((o, v.index, o.matrix_world@v.co))
kd=kdtree.KDTree(len(pts))
for i,(_,_,q) in enumerate(pts): kd.insert(q,i)
kd.balance()
for o,i,q in pts:
 _,_,d=kd.find(Vector((-q.x,q.y,q.z)))
 if d>.005: print('MISSING',o.name,i,tuple(round(x,4) for x in q),round(d,4))
for o,i,q in sorted(pts,key=lambda p:p[2].length,reverse=True)[:8]: print('FAR',o.name,i,tuple(round(x,4) for x in q),round(q.length,4))
for o in rig.children:
 if o.type=='MESH': print('PART',o.name,len(o.data.vertices),tuple(round(x,3) for x in o.location))
