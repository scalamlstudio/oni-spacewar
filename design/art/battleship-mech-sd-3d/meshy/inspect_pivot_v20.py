import bpy, os
from mathutils import Vector
bpy.ops.wm.open_mainfile(filepath=os.path.join(os.path.dirname(__file__),"mech_default_meshy_draft_v20.blend"))
rig=bpy.data.objects["MechRig"]
pts=[o.matrix_world @ v.co for o in rig.children if o.type=="MESH" for v in o.data.vertices]
print("RIG_ORIGIN",tuple(rig.matrix_world.translation))
print("MODEL_RADIUS",max(p.length for p in pts))
print("HEIGHT",max(p.z for p in pts)-min(p.z for p in pts))
print("EXTENTS",[(min(p[i] for p in pts),max(p[i] for p in pts)) for i in range(3)])
