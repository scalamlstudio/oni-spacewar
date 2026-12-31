import bpy, bmesh, os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v29.blend'))
for o in bpy.data.objects:
 if o.name.startswith(('Hip sleeve','Elbow sleeve')):
  bm=bmesh.new(); bm.from_mesh(o.data)
  print(o.name,'boundary edges',sum(e.is_boundary for e in bm.edges),'nonmanifold edges',sum(not e.is_manifold for e in bm.edges))
  bm.free()
