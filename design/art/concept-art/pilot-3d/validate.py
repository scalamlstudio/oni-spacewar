"""Round-trip the GLB through Blender and verify animation deforms its skin."""
import bpy, os, json
from mathutils import Vector
P=os.path.dirname(os.path.abspath(__file__))
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
bpy.ops.import_scene.gltf(filepath=os.path.join(P,'pilot-v1.glb'))
rig=next(o for o in bpy.context.scene.objects if o.type=='ARMATURE')
meshes=[o for o in bpy.context.scene.objects if o.type=='MESH' and any(m.type=='ARMATURE' for m in o.modifiers)]
assert len(meshes)==1
mesh=meshes[0]
assert any(m.type=='ARMATURE' for m in mesh.modifiers)
rig.animation_data_create()
for t in rig.animation_data.nla_tracks:t.mute=True
def vertices():
 bpy.context.view_layer.update();ev=mesh.evaluated_get(bpy.context.evaluated_depsgraph_get());me=ev.to_mesh();v=[ev.matrix_world@p.co for p in me.vertices];ev.to_mesh_clear();return v
report={'mesh':mesh.name,'bones':len(rig.data.bones),'clips':{}}
for name in ['idle','walk','interact']:
 action=next(a for a in bpy.data.actions if a.name==name or a.name.startswith(name+'_') or a.name.endswith('_'+name))
 rig.animation_data.action=action
 if hasattr(action,'slots') and action.slots:rig.animation_data.action_slot=action.slots[0]
 bpy.context.scene.frame_set(1);start=vertices()
 maxdelta=0
 for frame in [7,13,19,25]:
  bpy.context.scene.frame_set(frame);v=vertices();maxdelta=max(maxdelta,max((a-b).length for a,b in zip(start,v)))
 assert maxdelta>.003,(name,maxdelta)
 report['clips'][name]={'frames':list(action.frame_range),'max_vertex_motion_m':round(maxdelta,5)}
rig.animation_data.action=None;bpy.context.scene.frame_set(1);v=vertices()
report['bounds_blender_m']={'min':[round(min(p[i] for p in v),5) for i in range(3)],'max':[round(max(p[i] for p in v),5) for i in range(3)]}
assert abs(min(p.z for p in v))<.015
with open(os.path.join(P,'validation-v1.json'),'w') as f:json.dump(report,f,indent=2)
print('PILOT_ROUNDTRIP_PASS',report)
