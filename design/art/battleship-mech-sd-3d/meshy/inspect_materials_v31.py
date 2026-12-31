import bpy, os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v31.blend'))
o=bpy.data.objects['mesh_node']
for i,m in enumerate(o.data.materials): print('MATERIAL',i,m.name if m else 'EMPTY',tuple(m.diffuse_color) if m else ())
