import bpy, os
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
bpy.ops.import_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v33.glb'))
rig=next(o for o in bpy.context.scene.objects if o.type=='ARMATURE')
meshes=[o for o in bpy.context.scene.objects if o.type=='MESH']
print('REIMPORT_RIG',rig.name,'BONES',sorted(b.name for b in rig.data.bones))
print('REIMPORT_ACTIONS',[(a.name,tuple(a.frame_range)) for a in bpy.data.actions])
print('REIMPORT_SKIN',[(o.name,len(o.data.vertices),len(o.vertex_groups),sum(m.type=='ARMATURE' and m.object==rig for m in o.modifiers)) for o in meshes])
for action in bpy.data.actions:
 if action.name=='down':
  rig.animation_data_create(); rig.animation_data.action=action
  def vertices(frame):
   bpy.context.scene.frame_set(frame); deps=bpy.context.evaluated_depsgraph_get(); out={}
   for o in meshes:
    ev=o.evaluated_get(deps); mesh=ev.to_mesh()
    out[o.name]=[ev.matrix_world@v.co for v in mesh.vertices]; ev.to_mesh_clear()
   return out
  a=vertices(1); b=vertices(12)
  for name in a:
   ds=[(x-y).length for x,y in zip(a[name],b[name])]
   print('DOWN_MOTION',name,'max',round(max(ds,default=0),4),'moving',sum(x>.01 for x in ds),'of',len(ds))
