import bpy, math, os, sys
from mathutils import Vector, Matrix

OUT = os.path.dirname(os.path.abspath(__file__))
kind = sys.argv[-1]
assert kind in ('lancer', 'bloater', 'brood')
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)

def material(name, color, metallic=0, emission=0):
    m=bpy.data.materials.new(name); m.diffuse_color=(*color,1); m.use_nodes=True
    p=m.node_tree.nodes.get('Principled BSDF'); p.inputs['Base Color'].default_value=(*color,1); p.inputs['Metallic'].default_value=metallic; p.inputs['Roughness'].default_value=.34
    if emission: p.inputs['Emission Color'].default_value=(*color,1); p.inputs['Emission Strength'].default_value=emission
    return m
primary=material('primary',(.62,.54,.43),.25)
secondary=material('secondary',(.13,.20,.16),.08)
accent=material('accent',(.42,.55,.34),.12)
glow=material('glow',(.22,.68,.48),0,1.2)
parts=[]; pulse=[]
def ellipsoid(name, loc, scale, material, seg=16, rings=10, animate=False):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=seg, ring_count=rings, location=loc)
    o=bpy.context.object; o.name=name; o.scale=scale; bpy.ops.object.transform_apply(location=False,rotation=False,scale=True); o.data.materials.append(material)
    for p in o.data.polygons: p.use_smooth=True
    parts.append(o)
    if animate: pulse.append(o)
    return o
def tapered(name,a,b,r1,r2,material,vertices=8):
    a,b=Vector(a),Vector(b); d=b-a
    bpy.ops.mesh.primitive_cone_add(vertices=vertices,radius1=r1,radius2=r2,depth=d.length,location=(a+b)/2)
    o=bpy.context.object; o.name=name; o.rotation_euler=d.to_track_quat('Z','Y').to_euler(); o.data.materials.append(material); parts.append(o); return o
def shell(name,verts,faces,material):
    mesh=bpy.data.meshes.new(name); mesh.from_pydata(verts,[],faces); mesh.update(); o=bpy.data.objects.new(name,mesh); bpy.context.collection.objects.link(o); o.data.materials.append(material); parts.append(o)
    return o

# The creatures face Blender -Y, which the stock glTF exporter maps to +Z.
ellipsoid('body',(0,0,0),(.45,.60,.28),secondary)
ellipsoid('head',(0,-.50,-.06),(.27,.30,.20),secondary)
ellipsoid('glowing sensory node',(0,-.76,-.06),(.07,.05,.07),glow,10,6)
if kind in ('lancer','brood'):
    for side in (-1,1):
        for i,y in enumerate((-.38,-.03,.32)):
            w=(.64,.76,.64)[i]*(1 if side==1 else .90)
            if kind=='brood': w*=1.18
            shell('swept pearl plate',[(0,y-.37,.23),(side*.22,y-.32,.45),(side*w,y+.10,.16),(side*(w+.12),y+.42,.02),(side*.18,y+.30,.27),(0,y+.22,.30),(side*.20,y-.07,.32)],[(0,1,6),(1,2,6),(2,3,4,6),(4,5,6),(5,0,6)],primary)
if kind=='bloater':
    ellipsoid('inflating sac',(0,.08,.12),(.72,.78,.65),accent,20,12,True)
    # Pale shell ribs frame the swollen core without hiding its silhouette.
    for side in (-1,1):
        for y in (-.40,.05,.47):
            tapered('shell rib',(side*.12,y-.20,.68),(side*.68,y+.16,.22),.08,.035,primary)
    ellipsoid('dorsal cap',(0,.12,.62),(.36,.50,.10),primary)
if kind=='lancer':
    tapered('long forward lance',(0,-.44,.05),(0,-1.90,-.06),.20,.008,primary,10)
    tapered('lance keel',(0,-.50,-.12),(0,-1.65,-.10),.07,.005,accent)
if kind=='brood':
    for i,(x,y,z,r) in enumerate([(-.34,.25,-.26,.22),(.02,.39,-.29,.25),(.34,.22,-.28,.21),(-.19,.64,-.24,.20),(.22,.64,-.22,.18)]):
        ellipsoid('egg sac',(x,y,z),(r,r*1.08,r),accent if i%2 else glow,12,8,True)
    for side in (-1,1):
        tapered('chamber frame',(side*.50,-.15,-.04),(side*.66,.75,-.32),.075,.035,primary)
for side in (-1,1):
    for j,y in enumerate((-.35,.03,.39)):
        spread=1.0 if kind!='bloater' else 1.15
        a=(side*.30,y,-.08); b=(side*(.62+.07*j)*spread,y-.12,-.30); c=(side*(.80+.05*j)*spread,y+(-.27 if j==0 else .30),-.66+.04*j)
        tapered('joint',a,b,.10,.065,secondary); tapered('hook',b,c,.07,.008,primary)
    tapered('mandible',(side*.13,-.52,-.06),(side*.27,-.85,-.24),.065,.006,primary)

# Scale all geometry and pivots about the hit-sphere centre.
bpy.context.view_layer.update()
points=[o.matrix_world @ v.co for o in parts for v in o.data.vertices]
center=Vector(tuple((min(p[i] for p in points)+max(p[i] for p in points))/2 for i in range(3))) if kind=='lancer' else Vector((0,0,0))
for o in parts: o.location-=center
bpy.context.view_layer.update()
radius=max((o.matrix_world @ v.co).length for o in parts for v in o.data.vertices)
factor={'lancer':1.6, 'bloater':2.1, 'brood':2.6}[kind]/radius
for o in parts:
    o.location*=factor; o.scale*=factor
# Keep the head mesh in place while putting its glTF node origin in front
# of the centered pivot (Blender -Y exports as glTF +Z).
if kind=='lancer':
    head=next(o for o in parts if o.name=='head')
    delta=Vector((0,-.02-head.location.y,0))
    head.location+=delta
    head.data.transform(Matrix.Translation(-delta / factor))
bpy.ops.object.empty_add(type='PLAIN_AXES',location=(0,0,0)); root=bpy.context.object; root.name=kind
for o in parts: o.parent=root

def action(obj,name,keys):
    obj.animation_data_create(); obj.animation_data.action=None
    for frame,loc,rot,scale in keys:
        obj.location=loc; obj.rotation_euler=rot; obj.scale=scale
        obj.keyframe_insert(data_path='location',frame=frame,group='motion'); obj.keyframe_insert(data_path='rotation_euler',frame=frame,group='motion'); obj.keyframe_insert(data_path='scale',frame=frame,group='motion')
    act=obj.animation_data.action; act.name=name+'_'+obj.name
    track=obj.animation_data.nla_tracks.new(); track.name=name; track.strips.new(name,1,act); obj.animation_data.action=None
z=(0,0,0); one=(1,1,1)
clips={
 'idle':[(1,z,z,one),(16,(0,0,.035),z,(1.015,1.015,1.015)),(31,z,z,one)],
 'move':[(1,z,z,one),(9,(0,0,.06),(.04,0,.035),one),(17,z,z,one),(25,(0,0,.06),(-.04,0,-.035),one),(33,z,z,one)],
 'windup':[(1,z,z,one),(20,(0,.16,0),(.10,0,0),(1.10,1.10,1.10) if kind=='bloater' else one)],
 'attack':[(1,(0,.16,0),(.10,0,0),one),(7,(0,-.34,0),(-.10,0,0),(1.25,1.25,1.25) if kind=='bloater' else one),(16,z,z,one)],
 'death':[(1,z,z,one),(24,(0,0,-.35),(.15,.25,.35),(.60,.60,.60))]}
for name,keys in clips.items(): action(root,name,keys)
for obj in pulse:
    base=tuple(obj.location); sc=tuple(obj.scale); rot=tuple(obj.rotation_euler)
    for name in clips:
        peak=1.35 if name in ('windup','attack') else 1.08
        action(obj,name,[(1,base,rot,sc),(12,base,rot,tuple(s*peak for s in sc)),(24,base,rot,sc)])
scene=bpy.context.scene; scene.frame_set(1)
bpy.ops.object.select_all(action='DESELECT'); root.select_set(True)
for o in parts: o.select_set(True)
bpy.context.view_layer.objects.active=root
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT,kind+'.blend'))
bpy.ops.export_scene.gltf(filepath=os.path.join(OUT,kind+'.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
tris=sum(sum(len(p.vertices)-2 for p in o.data.polygons) for o in parts)
print('MODEL_CHECK',kind,'triangles',tris,'radius',radius*factor,'clips',list(clips))

# One transparent turnaround image, three views of the same static pose.
spacing=4.7 if kind=='brood' else 3.8 if kind=='bloater' else 3.1
root.animation_data_clear(); root.location=(-spacing,0,0); root.rotation_euler=(0,0,0); root.scale=(1,1,1)
for o in pulse: o.animation_data_clear()
for x,angle in ((0,math.pi/2),(spacing,math.pi)):
    rotation=Matrix.Rotation(angle,3,'Z')
    for o in parts:
        c=o.copy(); c.data=o.data; bpy.context.collection.objects.link(c); c.parent=None
        c.animation_data_clear(); c.location=Vector((x,0,0))+rotation @ o.location; c.rotation_euler=(rotation @ o.rotation_euler.to_matrix()).to_euler()
scene.render.engine='CYCLES'; scene.cycles.samples=24
scene.render.resolution_x=1200; scene.render.resolution_y=480; scene.render.resolution_percentage=100
scene.render.film_transparent=True; scene.render.image_settings.file_format='PNG'; scene.render.image_settings.color_mode='RGBA'; scene.world.color=(.18,.18,.18)
def light(loc,energy,size):
    bpy.ops.object.light_add(type='AREA',location=loc); o=bpy.context.object; o.data.energy=energy; o.data.shape='DISK'; o.data.size=size; o.rotation_euler=(Vector((0,0,0))-o.location).to_track_quat('-Z','Y').to_euler()
light((0,-5,7),1100,7); light((2,4,5),900,6)
bpy.ops.object.camera_add(location=(0,-11,5)); cam=bpy.context.object; cam.rotation_euler=(Vector((0,0,0))-cam.location).to_track_quat('-Z','Y').to_euler(); cam.data.type='ORTHO'; cam.data.ortho_scale=15 if kind=='brood' else 12.5 if kind=='bloater' else 10; scene.camera=cam
scene.render.filepath=os.path.join(OUT,kind+'-turnaround-v1.png'); bpy.ops.render.render(write_still=True)
