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
    bpy.ops.object.select_all(action='DESELECT'); o.select_set(True)
    bpy.context.view_layer.objects.active=o
    mod=o.modifiers.new('Silhouette-preserving reduction','DECIMATE'); mod.ratio=.05
    bpy.ops.object.modifier_apply(modifier=mod.name)
    planar=o.modifiers.new('Dissolve nearly planar faces','DECIMATE'); planar.decimate_type='DISSOLVE'; planar.angle_limit=math.radians(4)
    bpy.ops.object.modifier_apply(modifier=planar.name)
    # Mirror the positive-X half around the world centre, with a welded centre seam.
    bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)
    mirror=o.modifiers.new('Symmetry across X','MIRROR'); mirror.use_axis[0]=True
    mirror.use_bisect_axis[0]=True; mirror.use_clip=True; mirror.use_mirror_merge=True
    bpy.ops.object.modifier_apply(modifier=mirror.name)
    print('SYMMETRICAL REDUCED',o.name,len(o.data.polygons))
# Cut the generated tail from behind the waist, then close the cut with an exact boolean.
for o in meshes:
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0,1.0,-.40)); cutter=bpy.context.object
    cutter.dimensions=(.58,1.70,.94); bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    bpy.context.view_layer.objects.active=o
    mod=o.modifiers.new('Remove generated tail','BOOLEAN'); mod.operation='DIFFERENCE'; mod.solver='EXACT'; mod.object=cutter
    bpy.ops.object.modifier_apply(modifier=mod.name); bpy.data.objects.remove(cutter,do_unlink=True)
    print('TAIL CUT TRIANGLES',len(o.data.polygons))
# Smooth only the rough lower-leg surface, preserving the overall silhouette.
for o in meshes:
    vg=o.vertex_groups.new(name='Lower leg smoothing')
    for v in o.data.vertices:
        q=o.matrix_world @ v.co
        if q.z < -.65: vg.add([v.index], min(1.0, max(0.0, (-q.z-.65)*3)), 'REPLACE')
    mod=o.modifiers.new('Soften lower leg artifacts','SMOOTH'); mod.vertex_group=vg.name; mod.factor=.45; mod.iterations=3
    bpy.context.view_layer.objects.active=o; bpy.ops.object.modifier_apply(modifier=mod.name)
    # Darker recessed regions are separate tint-independent material zones.
    o.data.materials.append(secondary); o.data.materials.append(accent)
    for face in o.data.polygons:
        q=o.matrix_world @ (sum((o.data.vertices[i].co for i in face.vertices), Vector()) / len(face.vertices))
        if -.53 < q.z < -.36 and abs(q.x)<.49: face.material_index=1
        elif q.z < -1.13 and abs(q.x) > .22 and q.y < -.29: face.material_index=2
# Compact rear pack and paired short nozzles, inspired by the approved board.
def box(name,loc,size):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc); o=bpy.context.object; o.name=name; o.dimensions=size
    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    bevel=o.modifiers.new('Soft armor edges','BEVEL'); bevel.width=.025; bevel.segments=2
    bpy.context.view_layer.objects.active=o; bpy.ops.object.modifier_apply(modifier=bevel.name)
    o.data.materials.append(mat); return o
box('Backpack',(0,.36,.30),(.68,.20,.52))
for x in (-.19,.19):
    bpy.ops.mesh.primitive_cylinder_add(vertices=24,radius=.13,depth=.14,location=(x,.51,.19),rotation=(math.pi/2,0,0))
    o=bpy.context.object; o.name='Thruster housing'; o.data.materials.append(accent)
    bpy.ops.mesh.primitive_cylinder_add(vertices=24,radius=.085,depth=.015,location=(x,.59,.19),rotation=(math.pi/2,0,0))
    o=bpy.context.object; o.name='Thruster luminous inset'; o.data.materials.append(glow)
# Conform a V-shaped luminous visor to the generated face surface.
body=meshes[0]; bpy.context.view_layer.update(); dep=bpy.context.evaluated_depsgraph_get(); ev=body.evaluated_get(dep); inv=ev.matrix_world.inverted()
verts=[]
for x in (-.34,-.27,-.18,-.09,0,.09,.18,.27,.34):
    for z in (.70+abs(x)*.28,.79+abs(x)*.28):
        hit,loc,norm,idx=ev.ray_cast(inv @ Vector((x,-3,z)),(inv.to_3x3() @ Vector((0,1,0))).normalized())
        if not hit: raise RuntimeError('Visor ray missed mesh')
        q=ev.matrix_world @ loc; verts.append((x,q.y-.012,z))
# Make the conforming visor a precise mirror across the centreline.
for i in range(4):
    for j in range(2):
        a=2*i+j; b=2*(8-i)+j
        verts[a]=(verts[a][0],verts[b][1],verts[a][2])
faces=[(2*i,2*i+1,2*i+3,2*i+2) for i in range(8)]
mesh=bpy.data.meshes.new('Conforming visor'); mesh.from_pydata(verts,[],faces); mesh.update()
visor=bpy.data.objects.new('V visor draft',mesh); bpy.context.collection.objects.link(visor); visor.data.materials.append(glow)
# Cut bounded volumes from the reduced Meshy shell. Boolean intersections
# retain the source shape, while the difference and intersection create closed
# mating surfaces. Each cut-out receives one rigid bone weight.
rigid_parts=[]
def extract_region(name, centre, size, bone):
    bpy.ops.mesh.primitive_cube_add(size=1, location=centre)
    cutter=bpy.context.object; cutter.name=name+' cutting volume'; cutter.dimensions=size
    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    part=body.copy(); part.data=body.data.copy(); bpy.context.collection.objects.link(part); part.name=name
    for obj,operation in ((part,'INTERSECT'),(body,'DIFFERENCE')):
        bpy.ops.object.select_all(action='DESELECT'); obj.select_set(True); bpy.context.view_layer.objects.active=obj
        modifier=obj.modifiers.new(name+' closed cut','BOOLEAN'); modifier.operation=operation; modifier.solver='EXACT'; modifier.object=cutter
        bpy.ops.object.modifier_apply(modifier=modifier.name)
    bpy.data.objects.remove(cutter,do_unlink=True)
    print('EXTRACTED',name,len(part.data.polygons))
    rigid_parts.append((part,bone))
# Broad centre skirt and gauntlets; the cube boundaries are within joints.
extract_region('Full hip skirt',(0,0,-.46),(1.30,2.20,.52),'root')
extract_region('Left gauntlet',(.90,0,-.31),(.72,1.50,.75),'arm.L')
extract_region('Right gauntlet',(-.90,0,-.31),(.72,1.50,.75),'arm.R')
# Remove disconnected slivers left by Boolean operations; preserve substantial shells.
import bmesh
def remove_slivers(obj):
    bm=bmesh.new(); bm.from_mesh(obj.data); unseen=set(bm.verts); remove=[]; count=0
    while unseen:
        seed=unseen.pop(); component={seed}; stack=[seed]
        while stack:
            for edge in stack.pop().link_edges:
                for v in edge.verts:
                    if v in unseen: unseen.remove(v); component.add(v); stack.append(v)
        if len(component) < 20:
            remove.extend(component); count+=1
    if remove: bmesh.ops.delete(bm,geom=remove,context='VERTS')
    bm.to_mesh(obj.data); bm.free(); obj.data.update()
    print('REMOVED SLIVERS',obj.name,count)
for o in [body]+[piece for piece,bone in rigid_parts]: remove_slivers(o)
# Boolean cleanup can introduce small asymmetric triangulation; re-mirror central shells.
for o in (body, rigid_parts[0][0]):
    bpy.ops.object.select_all(action='DESELECT'); o.select_set(True); bpy.context.view_layer.objects.active=o
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    mirror=o.modifiers.new('Final centre symmetry','MIRROR'); mirror.use_bisect_axis[0]=True
    mirror.use_clip=True; mirror.use_mirror_merge=True
    bpy.ops.object.modifier_apply(modifier=mirror.name)

# A recessed waist core overlaps the upper and lower cut surfaces.
# Recessed articulated waist insert: a small faceted inner frame, blended
# between pelvis and torso, overlaps the cut surfaces without extending rearward.
bpy.ops.mesh.primitive_uv_sphere_add(segments=24, ring_count=12, location=(0,-.20,-.23))
core=bpy.context.object; core.name='Articulated inner waist'; core.scale=(.50,.30,.40)
bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
core.data.materials.append(secondary)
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
        if group == 'waist':
            t=max(0.,min(1.,(q.z+.48)/.52))
            groups['root'].add([v.index],1-t,'REPLACE'); groups['torso'].add([v.index],t,'REPLACE'); continue
        if group: groups[group].add([v.index],1.0,'REPLACE'); continue
        # Lower leg vertices must follow the corresponding leg, including near the centre line.
        if q.z < -.72:
            groups['leg.L' if q.x >= 0 else 'leg.R'].add([v.index],1.0,'REPLACE'); continue
        # Keep the core pelvis and the outer gauntlet masses rigidly attached.
        # Transition surfaces remain blended where the limbs meet the body.
        if abs(q.x) < .64 and -.205 <= q.z < .25:
            t=max(0.,min(1.,(q.z+.205)/.455))
            if t<1: groups['root'].add([v.index],1-t,'REPLACE')
            if t>0: groups['torso'].add([v.index],t,'REPLACE')
            continue
        if abs(q.x) > .72 and -.65 < q.z < .12:
            groups['arm.L' if q.x > 0 else 'arm.R'].add([v.index],1.0,'REPLACE'); continue
        def ramp(x,a,b): return max(0.,min(1.,(x-a)/(b-a)))
        pelvis=(1-ramp(abs(q.x),.16,.34))*ramp(-q.z,.20,.42)*(1-ramp(-q.z,.70,.95))
        leg=ramp(-q.z,.28,.52)*ramp(abs(q.x),.10,.24)*(1-pelvis); arm=ramp(abs(q.x),.47,.72)*(1-leg); head=ramp(q.z,.42,.70)*(1-arm)*(1-leg)
        weights={'head':head,'arm.L' if q.x>0 else 'arm.R':arm,'leg.L' if q.x>0 else 'leg.R':leg}
        weights['root']=pelvis
        weights['torso']=max(0.,1-sum(weights.values()))
        total=sum(weights.values())
        for n,w in weights.items():
            if w>0.0001: groups[n].add([v.index],w/total,'REPLACE')
    world=o.matrix_world.copy(); o.parent=rig; o.matrix_world=world
    m=o.modifiers.new('Draft skin','ARMATURE'); m.object=rig
for obj in [body,visor]+[o for o in bpy.context.scene.objects if o.type=='MESH' and o.name.startswith(('Backpack','Thruster'))]: bind(obj,'head' if obj==visor else 'torso' if obj!=body else None)
bind(core,'waist')
for piece,bone in rigid_parts: bind(piece,bone)
source=open(os.path.join(os.path.dirname(out),'build.py')).read()
animation_source=source[source.index('# animations as NLA tracks'):source.index('# Export only rig')]
# A more compact down pose reduces the exposed waist while retaining a readable fall.
animation_source=animation_source.replace("'down':(-.65,.35,.55)","'down':(-.30,.35,.48)")
exec(animation_source)
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True)
for obj in rig.children: obj.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(out,'mech_default_meshy_draft_v20.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out,'mech_default_meshy_draft_v20.blend'))
for name,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]: render('meshy-draft-v20-'+name,loc)

# Inspect each isolated animation at its keyed pose, without altering the saved rest scene.
for track in rig.animation_data.nla_tracks: track.mute=True
for track in rig.animation_data.nla_tracks:
    track.mute=False
    for frame in (1,12,24):
        scene.frame_set(frame)
        render('meshy-animation-v20-'+track.name+'-'+str(frame),(-6,-8,1.2))
    track.mute=True

# Render a thin dark wire overlay for topology inspection.
scene.frame_set(1)
rig.data.pose_position='REST'
wiremat=material('wire preview',(.012,.014,.016))
wire=body.copy(); wire.data=body.data.copy(); bpy.context.collection.objects.link(wire)
wire.name='Topology preview'; wire.data.materials.clear(); wire.data.materials.append(wiremat)
for face in wire.data.polygons: face.material_index=0
m=wire.modifiers.new('Visible topology','WIREFRAME'); m.thickness=.002; m.use_replace=True
render('meshy-wireframe-v20',(-6,-8,1.2))
