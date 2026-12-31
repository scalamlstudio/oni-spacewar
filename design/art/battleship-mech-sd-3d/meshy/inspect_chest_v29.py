import bpy, os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v28.blend'))
o=bpy.data.objects['mesh_node']
for iz in range(4):
 for ix in range(3):
  pts=[]
  for v in o.data.vertices:
   q=o.matrix_world@v.co
   if ix*.1<=q.x<(ix+1)*.1 and iz*.1<=q.z<(iz+1)*.1 and q.y<-.65: pts.append(q.y)
  print('CHEST',ix,iz,'n',len(pts),'y',round(min(pts),3) if pts else None,round(max(pts),3) if pts else None)
