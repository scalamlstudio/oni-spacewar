import bpy, math, os, sys
from mathutils import Vector, Matrix
OUT=os.path.dirname(os.path.abspath(__file__)); kind=sys.argv[-1]
assert kind in ('warden','hunter','gold_warden','elite_aura')
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
def mat(name,col,metal=0,emit=0):
 m=bpy.data.materials.new(name); m.diffuse_color=(*col,1); m.use_nodes=True; p=m.node_tree.nodes.get('Principled BSDF'); p.inputs['Base Color'].default_value=(*col,1); p.inputs['Metallic'].default_value=metal; p.inputs['Roughness'].default_value=.36
 if emit: p.inputs['Emission Color'].default_value=(*col,1); p.inputs['Emission Strength'].default_value=emit
 return m
primary=mat('primary',(.68,.60,.48),.25); secondary=mat('secondary',(.13,.19,.18)); accent=mat('accent',(.57,.42,.18),.5); glow=mat('glow',(.25,.72,.56),0,2)
parts=[]
def ell(name,loc,scale,material,seg=16,rings=10):
 bpy.ops.mesh.primitive_uv_sphere_add(segments=seg,ring_count=rings,location=loc); o=bpy.context.object; o.name=name; o.scale=scale; bpy.ops.object.transform_apply(location=False,rotation=False,scale=True); o.data.materials.append(material)
 for p in o.data.polygons:p.use_smooth=True
 parts.append(o); return o
def rod(name,a,b,r1,r2,material):
 a,b=Vector(a),Vector(b); d=b-a; bpy.ops.mesh.primitive_cone_add(vertices=8,radius1=r1,radius2=r2,depth=d.length,location=(a+b)/2); o=bpy.context.object; o.name=name; o.rotation_euler=d.to_track_quat('Z','Y').to_euler(); o.data.materials.append(material); parts.append(o)
def torus(name,major,minor,material,rot=(math.pi/2,0,0)):
 bpy.ops.mesh.primitive_torus_add(major_segments=48,minor_segments=8,major_radius=major,minor_radius=minor,rotation=rot); o=bpy.context.object; o.name=name; o.data.materials.append(material); parts.append(o)
if kind=='elite_aura':
 for rot in ((0,0,0),(math.pi/2,0,0),(math.pi/2,0,math.pi/2)): torus('aura orbit',.92,.025,glow,rot)
 for i in range(9):
  a=i*math.tau/9; ell('aura mote',(math.cos(a)*.95,0,math.sin(a)*.95),(.045,.045,.045),glow,8,6)
else:
 ell('body',(0,0,0),(.46,.66,.34),secondary); ell('head',(0,-.5,0),(.28,.32,.23),primary); ell('sensory node',(0,-.79,.03),(.11,.07,.09),glow,12,8)
 if kind in ('warden','gold_warden'):
  ell('shield mantle',(0,-.05,.24),(.90,.64,.20),primary,24,12); ell('mantle ridge',(0,.15,.43),(.18,.34,.045),accent)
  for side in (-1,1):
   ell('shield lobe',(side*.67,-.17,.12),(.35,.58,.18),primary)
   rod('shield spur',(side*.57,-.28,.20),(side*1.12,-.68,.13),.13,.01,primary)
  if kind=='gold_warden':
   torus('gold crown ring',1.26,.065,accent)
   for i in range(8):
    a=i*math.tau/8; rod('ring thorn',(1.23*math.cos(a),0,1.23*math.sin(a)),(1.43*math.cos(a),0,1.43*math.sin(a)),.075,.005,accent)
 else:
  for side in (-1,1):
   for i,y in enumerate((-.25,.15,.48)):
    ell('overlapping dorsal shell',(side*.25,y,.25),(.35,.30,.13),primary)
   rod('swept hunting blade',(side*.35,-.32,.05),(side*1.15,-1.1,-.02),.16,.008,primary)
   rod('rear fin',(side*.4,.35,.12),(side*1.05,1.0,.48),.12,.008,accent)
 for side in (-1,1):
  for j,y in enumerate((-.28,.12,.46)):
   a=(side*.35,y,-.06); b=(side*(.68+j*.04),y-.05,-.26); c=(side*(.93+j*.09),y+.30,-.50)
   rod('joint',a,b,.11,.065,secondary); rod('hook',b,c,.07,.006,primary)
# Normalize maximum radius about the hit-sphere centre.
bpy.context.view_layer.update(); radius=max((o.matrix_world @ v.co).length for o in parts for v in o.data.vertices)
target={'warden':1.75,'hunter':3.5,'gold_warden':8,'elite_aura':1}[kind]; factor=target/radius
for o in parts:o.location*=factor; o.scale*=factor
bpy.ops.object.empty_add(type='PLAIN_AXES'); root=bpy.context.object; root.name=kind
for o in parts:o.parent=root
if kind!='elite_aura':
 z=(0,0,0); one=(1,1,1); t=target
 clips={'idle':[(1,z,z,one),(16,(0,0,.02*t),z,(1.02,)*3),(31,z,z,one)],'move':[(1,z,z,one),(12,(0,0,.04*t),(.04,0,.04),one),(24,z,z,one)],'windup':[(1,z,z,one),(20,(0,.12*t,0),(.18,0,0),one)],'attack':[(1,(0,.12*t,0),(.18,0,0),one),(7,(0,-.25*t,0),(-.18,0,0),one),(16,z,z,one)],'death':[(1,z,z,one),(24,(0,0,-.2*t),(.3,.3,.4),(.6,)*3)]}
 for name,keys in clips.items():
  root.animation_data_create(); root.animation_data.action=None
  for f,loc,rot,sc in keys:
   root.location=loc; root.rotation_euler=rot; root.scale=sc
   for prop in ('location','rotation_euler','scale'):root.keyframe_insert(data_path=prop,frame=f)
  act=root.animation_data.action; act.name=name; track=root.animation_data.nla_tracks.new(); track.name=name; track.strips.new(name,1,act); root.animation_data.action=None
scene=bpy.context.scene; scene.frame_set(1); bpy.ops.object.select_all(action='DESELECT'); root.select_set(True)
for o in parts:o.select_set(True)
bpy.context.view_layer.objects.active=root; bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT,kind+'.blend')); bpy.ops.export_scene.gltf(filepath=os.path.join(OUT,kind+'.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
print('MODEL_CHECK',kind,'triangles',sum(sum(len(p.vertices)-2 for p in o.data.polygons) for o in parts),'radius',target)
root.animation_data_clear(); root.location=(-2.35*target,0,0); root.rotation_euler=(0,0,0); root.scale=(1,1,1)
for x,angle in ((0,math.pi/2),(2.35*target,math.pi)):
 rotation=Matrix.Rotation(angle,3,'Z')
 for o in parts:
  c=o.copy(); c.data=o.data; bpy.context.collection.objects.link(c); c.parent=None; c.location=Vector((x,0,0))+rotation @ o.location; c.rotation_euler=(rotation @ o.rotation_euler.to_matrix()).to_euler()
scene.render.engine='CYCLES'; scene.cycles.samples=16; scene.render.resolution_x=1200; scene.render.resolution_y=480; scene.render.resolution_percentage=100; scene.render.film_transparent=True; scene.render.image_settings.file_format='PNG'; scene.render.image_settings.color_mode='RGBA'; scene.world.color=(.18,.18,.18)
def light(loc,energy,size):
 bpy.ops.object.light_add(type='AREA',location=loc); o=bpy.context.object; o.data.energy=energy*target*target; o.data.shape='DISK'; o.data.size=size*target; o.rotation_euler=(-o.location).to_track_quat('-Z','Y').to_euler()
light((0,-5*target,7*target),1100,7); light((2*target,4*target,5*target),900,6)
bpy.ops.object.camera_add(location=(0,-11*target,5*target)); cam=bpy.context.object; cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler(); cam.data.type='ORTHO'; cam.data.ortho_scale=7.4*target; scene.camera=cam; scene.render.filepath=os.path.join(OUT,kind+'-turnaround-v1.png'); bpy.ops.render.render(write_still=True)
