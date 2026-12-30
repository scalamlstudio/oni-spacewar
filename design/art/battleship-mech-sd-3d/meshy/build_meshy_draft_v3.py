import bpy, os, math
from mathutils import Vector
out=os.path.dirname(os.path.abspath(__file__))
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
bpy.ops.import_scene.fbx(filepath=os.path.join(out,'mech_default_meshy_v1.fbx'))
meshes=[o for o in bpy.context.scene.objects if o.type=='MESH']
print('MESHES',[(o.name,tuple(o.dimensions),tuple(o.location)) for o in meshes])
for o in meshes:
    bpy.context.view_layer.objects.active=o
    o.select_set(True)
    bpy.ops.object.transform_apply(location=False,rotation=True,scale=True)
    o.select_set(False)
points=[o.matrix_world @ Vector(v) for o in meshes for v in o.bound_box]
lo=Vector(tuple(min(p[i] for p in points) for i in range(3))); hi=Vector(tuple(max(p[i] for p in points) for i in range(3)))
center=(lo+hi)*.5; scale=3/(hi.z-lo.z)
for o in meshes:
    o.location=(o.location-center)*scale; o.scale*=scale
bpy.context.view_layer.update()
def material(name,color,emission=0):
    m=bpy.data.materials.new(name); m.diffuse_color=(*color,1); m.use_nodes=True
    node=m.node_tree.nodes.get('Principled BSDF'); node.inputs['Base Color'].default_value=(*color,1)
    if emission:
        node.inputs['Emission Color'].default_value=(*color,1); node.inputs['Emission Strength'].default_value=emission
    return m
mat=material('primary',(.32,.35,.37)); secondary=material('secondary',(.12,.14,.16)); accent=material('accent',(.06,.075,.085)); glow=material('glow',(.20,.8,1),2.0)
for o in meshes:
    o.data.materials.clear(); o.data.materials.append(mat)
    for p in o.data.polygons: p.use_smooth=True
scene=bpy.context.scene
scene.render.engine='CYCLES'; scene.cycles.samples=24
scene.render.resolution_x=640; scene.render.resolution_y=640; scene.render.resolution_percentage=100
scene.render.image_settings.file_format='PNG'; scene.render.film_transparent=True
scene.world.color=(.22,.22,.22)
def area(loc,power,size):
    bpy.ops.object.light_add(type='AREA', location=loc); o=bpy.context.object; o.data.energy=power; o.data.shape='DISK'; o.data.size=size; o.rotation_euler=(Vector((0,0,0))-o.location).to_track_quat('-Z','Y').to_euler()
area((4,-6,7),350,5); area((-5,-3,3),200,5); area((2,5,4),350,4)
bpy.ops.object.camera_add(); cam=bpy.context.object; cam.data.type='ORTHO'; cam.data.ortho_scale=4.1; scene.camera=cam
def render(name,loc):
    cam.location=loc; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); scene.render.filepath=os.path.join(out,name+'.png'); bpy.ops.render.render(write_still=True)
# The raw source preview from v1 is retained unchanged.
for o in meshes:
    bpy.context.view_layer.objects.active=o
    mod=o.modifiers.new('Silhouette-preserving reduction','DECIMATE'); mod.ratio=.108
    bpy.ops.object.modifier_apply(modifier=mod.name)
    print('REDUCED',o.name,len(o.data.polygons))
# Cut the generated tail from behind the waist, then close the cut with an exact boolean.
for o in meshes:
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0,1.0,-.40)); cutter=bpy.context.object
    cutter.dimensions=(.58,1.70,.94); bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    bpy.context.view_layer.objects.active=o
    mod=o.modifiers.new('Remove generated tail','BOOLEAN'); mod.operation='DIFFERENCE'; mod.solver='EXACT'; mod.object=cutter
    bpy.ops.object.modifier_apply(modifier=mod.name); bpy.data.objects.remove(cutter,do_unlink=True)
    print('TAIL CUT TRIANGLES',len(o.data.polygons))
# Compact rear pack and paired short nozzles, inspired by the approved board.
def box(name,loc,size):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc); o=bpy.context.object; o.name=name; o.dimensions=size
    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    bevel=o.modifiers.new('Soft armor edges','BEVEL'); bevel.width=.045; bevel.segments=3
    bpy.context.view_layer.objects.active=o; bpy.ops.object.modifier_apply(modifier=bevel.name)
    o.data.materials.append(mat); return o
box('Backpack',(0,.43,.30),(.68,.27,.52))
for x in (-.19,.19):
    bpy.ops.mesh.primitive_cylinder_add(vertices=24,radius=.13,depth=.14,location=(x,.62,.19),rotation=(math.pi/2,0,0))
    o=bpy.context.object; o.name='Thruster housing'; o.data.materials.append(secondary)
    bpy.ops.mesh.primitive_cylinder_add(vertices=24,radius=.085,depth=.015,location=(x,.695,.19),rotation=(math.pi/2,0,0))
    o=bpy.context.object; o.name='Thruster luminous inset'; o.data.materials.append(glow)
# Conform a V-shaped luminous visor to the generated face surface.
body=meshes[0]; bpy.context.view_layer.update(); dep=bpy.context.evaluated_depsgraph_get(); ev=body.evaluated_get(dep); inv=ev.matrix_world.inverted()
verts=[]
for x in (-.34,-.27,-.18,-.09,0,.09,.18,.27,.34):
    for z in (.70+abs(x)*.28,.79+abs(x)*.28):
        hit,loc,norm,idx=ev.ray_cast(inv @ Vector((x,-3,z)),(inv.to_3x3() @ Vector((0,1,0))).normalized())
        if not hit: raise RuntimeError('Visor ray missed mesh')
        q=ev.matrix_world @ loc; verts.append((x,q.y-.012,z))
faces=[(2*i,2*i+1,2*i+3,2*i+2) for i in range(8)]
mesh=bpy.data.meshes.new('Conforming visor'); mesh.from_pydata(verts,[],faces); mesh.update()
visor=bpy.data.objects.new('V visor draft',mesh); bpy.context.collection.objects.link(visor); visor.data.materials.append(glow)
# The existing shared bone names and clips are used for this first skinning draft.
arm=bpy.data.armatures.new('MechRig'); rig=bpy.data.objects.new('MechRig',arm); bpy.context.collection.objects.link(rig)
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True); bpy.context.view_layer.objects.active=rig; bpy.ops.object.mode_set(mode='EDIT')
for name,head,tail,parent in [('root',(0,0,0),(0,0,.25),None),('torso',(0,0,0),(0,0,.55),'root'),('head',(0,0,.55),(0,0,1.25),'torso'),('arm.L',(.62,0,.45),(.83,0,-.25),'torso'),('arm.R',(-.62,0,.45),(-.83,0,-.25),'torso'),('leg.L',(.34,0,-.32),(.37,0,-1.25),'root'),('leg.R',(-.34,0,-.32),(-.37,0,-1.25),'root')]:
    b=arm.edit_bones.new(name); b.head=head; b.tail=tail
    if parent: b.parent=arm.edit_bones[parent]
bpy.ops.object.mode_set(mode='OBJECT'); rig.select_set(False)
def bind(o,group=None):
    names=['root','torso','head','arm.L','arm.R','leg.L','leg.R']; groups={n:o.vertex_groups.new(name=n) for n in names}
    for v in o.data.vertices:
        q=o.matrix_world @ v.co
        n=group or ('head' if q.z>.57 and abs(q.x)<.59 else ('arm.L' if q.x>0 else 'arm.R') if abs(q.x)>.59 and q.z<.59 else ('leg.L' if q.x>0 else 'leg.R') if q.z<-.48 else 'torso')
        groups[n].add([v.index],1.0,'REPLACE')
    world=o.matrix_world.copy(); o.parent=rig; o.matrix_world=world
    m=o.modifiers.new('Draft skin','ARMATURE'); m.object=rig
for obj in [body,visor]+[o for o in bpy.context.scene.objects if o.type=='MESH' and o.name.startswith(('Backpack','Thruster'))]: bind(obj,'head' if obj==visor else 'torso' if obj!=body else None)
source=open(os.path.join(os.path.dirname(out),'build.py')).read()
exec(source[source.index('# animations as NLA tracks'):source.index('# Export only rig')])
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for obj in rig.children: obj.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(out,'mech_default_meshy_draft_v3.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out,'mech_default_meshy_draft_v3.blend'))
for name,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]: render('meshy-draft-v3-'+name,loc)
