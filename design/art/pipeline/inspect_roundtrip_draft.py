"""Measure evaluated rest geometry of an imported GLB (Blender coordinates)."""
import bpy, json, math, sys
from mathutils import Vector, kdtree
source, output = sys.argv[sys.argv.index('--')+1:]
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
bpy.ops.import_scene.gltf(filepath=source)
scene=bpy.context.scene
for obj in scene.objects:
    if obj.type=='ARMATURE': obj.data.pose_position='REST'
    if obj.animation_data:
        for track in obj.animation_data.nla_tracks: track.mute=True
    if obj.type=='MESH' and obj.data.shape_keys:
        for shape in list(obj.data.shape_keys.key_blocks)[1:]: shape.value=0
scene.frame_set(1); bpy.context.view_layer.update()
vertices={}
deps=bpy.context.evaluated_depsgraph_get()
for obj in scene.objects:
    if obj.type!='MESH' or any(c.name=='glTF_not_exported' for c in obj.users_collection): continue
    ev=obj.evaluated_get(deps); mesh=ev.to_mesh()
    vertices[obj.name]=[ev.matrix_world @ v.co for v in mesh.vertices]
    ev.to_mesh_clear()
allpoints=[v for pts in vertices.values() for v in pts]
mins=[min(v[i] for v in allpoints) for i in range(3)]
maxs=[max(v[i] for v in allpoints) for i in range(3)]
pairs={}
for name, pts in vertices.items():
    if not name.endswith('_L'): continue
    other=name[:-2]+'_R'
    if other not in vertices: continue
    target=vertices[other]; tree=kdtree.KDTree(len(target))
    for i, v in enumerate(target): tree.insert(v,i)
    tree.balance()
    distances=[tree.find(Vector((-v.x,v.y,v.z)))[2] for v in pts]
    pairs[name[:-2]]={'left_vertices':len(pts),'right_vertices':len(target),
                      'max_distance_m':max(distances),'mean_distance_m':sum(distances)/len(distances)}
report={'source':source.split('/')[-1], 'bounds_blender_xyz':{'min':mins,'max':maxs,
        'extent':[maxs[i]-mins[i] for i in range(3)],'centre':[(maxs[i]+mins[i])/2 for i in range(3)]},
        'max_radius_m':max(v.length for v in allpoints), 'mirror_pairs':pairs,
        'note':'Rest-pose nearest-vertex check; does not establish topology, surface watertightness or animation quality.'}
with open(output,'w') as f:json.dump(report,f,indent=2); f.write('\n')
print(json.dumps(report,indent=2))
