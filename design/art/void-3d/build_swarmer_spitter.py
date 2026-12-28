import bpy, math, os, sys
from mathutils import Vector

OUT = os.path.dirname(os.path.abspath(__file__))
kind = sys.argv[-1] if sys.argv[-1] in ('swarmer','spitter') else 'swarmer'
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)

def material(name, color, metallic=0, emission=0):
    m=bpy.data.materials.new(name); m.diffuse_color=(*color,1); m.use_nodes=True
    p=m.node_tree.nodes.get('Principled BSDF'); p.inputs['Base Color'].default_value=(*color,1); p.inputs['Metallic'].default_value=metallic; p.inputs['Roughness'].default_value=.36
    if emission: p.inputs['Emission Color'].default_value=(*color,1); p.inputs['Emission Strength'].default_value=emission
    return m
primary=material('primary',(.52,.45,.34),.25)
secondary=material('secondary',(.16,.22,.17),.1)
accent=material('accent',(.38,.58,.40),.15)
glow=material('glow',(.18,.65,.46),0,1.4)
def mat(m): return primary if kind=='swarmer' else m
def ellipsoid(name, loc, scale, m, seg=12, rings=8):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=seg, ring_count=rings, location=loc)
    o=bpy.context.object; o.name=name; o.scale=scale; bpy.ops.object.transform_apply(location=False,rotation=False,scale=True); o.data.materials.append(mat(m))
    for p in o.data.polygons: p.use_smooth=True
    return o
def tapered(name, a, b, r1, r2, m, vertices=7):
    a,b=Vector(a),Vector(b); d=b-a
    bpy.ops.mesh.primitive_cone_add(vertices=vertices, radius1=r1, radius2=r2, depth=d.length, location=(a+b)/2)
    o=bpy.context.object; o.name=name; o.rotation_euler=d.to_track_quat('Z','Y').to_euler(); o.data.materials.append(mat(m)); return o
def shell(name, verts, faces, m):
    mesh=bpy.data.meshes.new(name); mesh.from_pydata(verts,[],faces); mesh.update(); o=bpy.data.objects.new(name,mesh); bpy.context.collection.objects.link(o); o.data.materials.append(mat(m)); return o

# Blender -Y is the creature's forward direction and exports to glTF +Z.
ellipsoid('thorax',(0,0,0),(.42,.55,.30),secondary)
ellipsoid('head',(0,-.48,-.06),(.25,.28,.20),secondary)
# Layered, swept shell plates: asymmetric tips preserve a living silhouette.
for side in (-1,1):
    for i,y in enumerate((-.38,-.02,.32)):
        width=(.67,.74,.60)[i]*(1.0 if side==1 else .91)
        verts=[(0,y-.38,.25), (side*.24,y-.34,.44), (side*width,y+.13,.18), (side*(width+.10),y+.42,.04), (side*.19,y+.29,.28), (0,y+.24,.30), (side*.21,y-.08,.31)]
        faces=[(0,1,6),(1,2,6),(2,3,4,6),(4,5,6),(5,0,6)]
        shell('swept carapace',verts,faces,primary)
    # Three tapered, bent appendages each side.
    for j,y in enumerate((-.34,.02,.35)):
        root=(side*.28,y,-.10); knee=(side*(.61+.07*j),y-.12,-.29); tip=(side*(.79+.05*j),y-.28 if j==0 else y+.30,-.67+.04*j)
        tapered('upper limb',root,knee,.115,.070,secondary)
        tapered('hooked limb',knee,tip,.075,.008,primary)
    tapered('forward mandible',(side*.12,-.53,-.06),(side*.27,-.87,-.25),.07,.006,primary)
if kind=='spitter':
    tapered('sac neck',(0,.34,.02),(0,.64,.01),.21,.20,secondary,10)
    ellipsoid('shooting bulb',(0,.84,.04),(.36,.47,.33),accent,16,10)
    for side in (-1,1):
        tapered('sac rib',(side*.15,.57,.29),(side*.18,1.14,.19),.026,.008,primary)
    ellipsoid('muzzle glow',(0,-.73,-.08),(.08,.055,.08),glow,10,6)

# Preserve Spitter's material color zones as vertex colors in one shared material.
if kind=='spitter':
    primary.name='source primary'
    shared=bpy.data.materials.new('primary'); shared.use_nodes=True
    nodes=shared.node_tree.nodes; shader=nodes.get('Principled BSDF')
    shader.inputs['Roughness'].default_value=.36
    color=nodes.new('ShaderNodeVertexColor'); color.layer_name='Color'
    shared.node_tree.links.new(color.outputs['Color'],shader.inputs['Base Color'])
    for part in list(bpy.context.scene.objects):
        if part.type!='MESH': continue
        original=part.data.materials[0]
        layer=part.data.color_attributes.new(name='Color',type='BYTE_COLOR',domain='CORNER')
        for loop in layer.data: loop.color=original.diffuse_color
        part.data.materials.clear(); part.data.materials.append(shared)

# Join to one pivot-centred mesh, then scale the full silhouette to 2.6m.
bpy.ops.object.select_all(action='SELECT'); bpy.context.view_layer.objects.active=bpy.context.selected_objects[0]; bpy.ops.object.join(); obj=bpy.context.object; obj.name=kind
bpy.ops.object.transform_apply(location=False,rotation=True,scale=True)
bpy.context.scene.cursor.location=(0,0,0); bpy.ops.object.origin_set(type='ORIGIN_CURSOR')
maxrad=max(v.co.length for v in obj.data.vertices); factor=1.3/maxrad
for v in obj.data.vertices: v.co*=factor
bpy.ops.object.select_all(action='DESELECT'); obj.select_set(True); bpy.context.view_layer.objects.active=obj
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT,kind+'.blend'))
bpy.ops.export_scene.gltf(filepath=os.path.join(OUT,kind+'.glb'),export_format='GLB',use_selection=True,export_animations=False)
tris=sum(len(p.vertices)-2 for p in obj.data.polygons)
print('MODEL_CHECK',kind,'triangles',tris,'radius',max(v.co.length for v in obj.data.vertices),'materials',len(obj.data.materials))

# One transparent still with three simultaneous views; the exported model remains untouched.
obj.location.x=-3.0
for x,angle in ((0,math.pi/2),(3.0,math.pi)):
    copy=obj.copy(); copy.data=obj.data; bpy.context.collection.objects.link(copy); copy.location.x=x; copy.rotation_euler.z=angle
scene=bpy.context.scene; scene.render.engine='CYCLES'; scene.cycles.samples=24
scene.render.resolution_x=1200; scene.render.resolution_y=480; scene.render.resolution_percentage=100
scene.render.film_transparent=True; scene.render.image_settings.file_format='PNG'; scene.render.image_settings.color_mode='RGBA'
scene.world.color=(.18,.18,.18)
def light(loc,energy,size):
    bpy.ops.object.light_add(type='AREA',location=loc); o=bpy.context.object; o.data.energy=energy; o.data.shape='DISK'; o.data.size=size; o.rotation_euler=(Vector((0,0,0))-o.location).to_track_quat('-Z','Y').to_euler()
light((0,-5,7),1100,7); light((2,4,5),900,6)
bpy.ops.object.camera_add(location=(0,-11,5)); cam=bpy.context.object; cam.rotation_euler=(Vector((0,0,0))-cam.location).to_track_quat('-Z','Y').to_euler(); cam.data.type='ORTHO'; cam.data.ortho_scale=9.5; scene.camera=cam
scene.render.filepath=os.path.join(OUT,kind+'-turnaround-v1.png'); bpy.ops.render.render(write_still=True)
