import bpy, os
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v26.blend'))
bpy.data.objects['MechRig'].data.pose_position='REST'; bpy.context.view_layer.update()
for name,points in [('Left gauntlet',[(.9,-.3),(.9,-.15),(.9,-.45),(.75,-.3),(1.05,-.3)]),('mesh_node',[(0,.15),(.2,.15),(.2,.3),(.4,-1.1),(.4,-1.25),(.55,-1.1)])]:
 o=bpy.data.objects[name]; inv=o.matrix_world.inverted()
 for x,z in points:
  hit,loc,norm,face=o.ray_cast(inv@Vector((x,-3,z)),(inv.to_3x3()@Vector((0,1,0))).normalized())
  print('RAY',name,x,z,tuple(round(a,4) for a in o.matrix_world@loc) if hit else 'MISS')
