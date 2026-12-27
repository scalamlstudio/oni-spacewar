"""Rebuild Pilot v1 with Blender 5.3; output beside this script."""
import bpy, math, os
from mathutils import Vector
P=os.path.dirname(os.path.abspath(__file__))
bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False)
def mat(n,c,metal=0,rough=.42):
 m=bpy.data.materials.new(n); m.diffuse_color=(*c,1); m.use_nodes=True
 s=m.node_tree.nodes.get('Principled BSDF'); s.inputs['Base Color'].default_value=(*c,1); s.inputs['Metallic'].default_value=metal; s.inputs['Roughness'].default_value=rough
 return m
orange=mat('fur_orange',(.9,.34,.065)); cream=mat('fur_cream',(1,.82,.5)); stripe=mat('tabby_ochre',(.49,.16,.025)); pink=mat('ear_nose_rose',(.95,.3,.35)); teal=mat('primary',(.025,.48,.5)); dark=mat('secondary',(.035,.055,.08)); gold=mat('accent',(1,.55,.055),.4); lens=mat('goggle_glass',(.04,.65,.73),.55,.16); white=mat('eye_white',(1,.96,.85)); black=mat('eye_ink',(.008,.012,.025),0,.16)
parts=[]
def uv(n,loc,scale,ma,bone='chest',seg=20,rings=12):
 bpy.ops.mesh.primitive_uv_sphere_add(segments=seg,ring_count=rings,location=loc); o=bpy.context.object; o.name=n; o.scale=scale; bpy.ops.object.transform_apply(location=False,rotation=False,scale=True); o.data.materials.append(ma)
 for p in o.data.polygons:p.use_smooth=True
 parts.append((o,bone)); return o
def tube(n,pts,r,ma,bone):
 c=bpy.data.curves.new(n,'CURVE'); c.dimensions='3D'; c.bevel_depth=r; c.bevel_resolution=3
 s=c.splines.new('BEZIER'); s.bezier_points.add(len(pts)-1)
 for b,co in zip(s.bezier_points,pts):b.co=co;b.handle_left_type='AUTO';b.handle_right_type='AUTO'
 o=bpy.data.objects.new(n,c); bpy.context.collection.objects.link(o);o.data.materials.append(ma); bpy.context.view_layer.objects.active=o;o.select_set(True);bpy.ops.object.convert(target='MESH');o.select_set(False);parts.append((o,bone));return o
# 1.4m chubby crew proportions, feet on z=0, facing Blender -Y.
uv('flight_suit',(0,0,.43),(.36,.24,.36),teal)
uv('cream_belly',(0,-.225,.43),(.22,.045,.23),cream)
for side,x in [('L',.19),('R',-.19)]:
 uv('boot_'+side,(x,-.055,.10),(.155,.20,.10),dark,'foot.'+side)
 uv('boot_toe_'+side,(x,-.15,.11),(.14,.12,.075),teal,'foot.'+side)
 uv('leg_'+side,(x,0,.23),(.125,.135,.17),teal,'leg.'+side)
 uv('sleeve_'+side,(x*1.85,0,.53),(.14,.15,.19),teal,'arm.'+side)
 uv('cuff_'+side,(x*2,-.08,.43),(.125,.12,.08),dark,'arm.'+side)
 uv('paw_'+side,(x*2,-.12,.40),(.115,.11,.105),orange,'hand.'+side)
 tube('harness_'+side,[(x*1.3,-.16,.70),(x*1.4,-.23,.49),(x*1.25,-.19,.23)],.028,dark,'chest')
 uv('buckle_'+side,(x*1.3,-.24,.27),(.055,.025,.065),gold)
uv('head',(0,-.015,.96),(.43,.29,.34),orange,'head',32,24)
for x in [-.28,.28]:
 uv('puffy_cheek',(x,-.105,.88),(.19,.23,.16),orange,'head')
 # Rounded triangular ears, with inset rose triangles.
 for inset,ma in [(False,orange),(True,pink)]:
  w=.145 if not inset else .092; z=1.12 if not inset else 1.22; top=1.56 if not inset else 1.48; y=-.11 if not inset else -.165
  verts=[(x-w,y-.045,z),(x+w,y-.045,z),(x+(.035 if x>0 else -.035),y,top),(x,y+.12,z+.05)]
  me=bpy.data.meshes.new('ear');me.from_pydata(verts,[],[(0,1,2),(0,3,1),(1,3,2),(2,3,0)]);me.update();o=bpy.data.objects.new('inner_ear' if inset else 'ear',me);bpy.context.collection.objects.link(o);o.data.materials.append(ma);be=o.modifiers.new('soft_edges','BEVEL');be.width=.025 if not inset else .014;be.segments=3;parts.append((o,'head'))
for x in [-.17,.17]:
 uv('eye_rim',(x,-.285,.98),(.118,.043,.145),cream,'head')
 uv('eye',(x,-.322,.985),(.087,.032,.115),black,'head')
 uv('eye_sparkle',(x-.025,-.352,1.032),(.026,.009,.029),white,'head',16,10)
uv('muzzle',(0,-.29,.835),(.19,.085,.12),cream,'head')
uv('nose',(0,-.378,.87),(.041,.022,.025),pink,'head')
for s in [-1,1]:
 tube('smile',[(0,-.379,.856),(s*.027,-.382,.821),(s*.061,-.37,.837)],.008,dark,'head')
 for j in range(2):
  uv('cheek_stripe',(s*.371,-.207,.91+j*.075),(.064,.023,.019),stripe,'head',16,10)
for x in [-.09,0,.09]:uv('forehead_stripe',(x,-.263,1.18),(.022,.019,.065),stripe,'head',16,10)
tube('goggle_strap',[(-.4,0,1.13),(-.31,.23,1.16),(0,.285,1.17),(.31,.23,1.16),(.4,0,1.13)],.038,dark,'head')
for x in [-.17,.17]:
 uv('goggle_frame',(x,-.235,1.226),(.157,.071,.092),dark,'head')
 uv('goggle_lens',(x,-.29,1.237),(.127,.03,.065),lens,'head')
tube('goggle_bridge',[(-.035,-.26,1.23),(0,-.28,1.24),(.035,-.26,1.23)],.022,dark,'head')
uv('collar',(0,-.025,.735),(.28,.23,.065),dark)
uv('gold_zip',(0,-.254,.68),(.042,.02,.055),gold)
uv('flight_pack',(0,.23,.48),(.23,.10,.23),dark)
tube('tail',[(0,.18,.29),(.30,.29,.28),(.48,.28,.43),(.49,.24,.68),(.42,.20,.76)],.075,orange,'tail')
uv('tail_tip',(.42,.20,.76),(.075,.075,.08),cream,'tail')
# Reusable, named deform skeleton; weighted pieces stay with Art, no runtime fixes.
bpy.ops.object.select_all(action='DESELECT');bpy.ops.object.armature_add();rig=bpy.context.object;rig.name='OniCrewRig';bpy.ops.object.mode_set(mode='EDIT');rig.data.edit_bones.remove(rig.data.edit_bones[0])
def bone(n,h,t,parent=None):
 b=rig.data.edit_bones.new(n);b.head=h;b.tail=t
 if parent:b.parent=rig.data.edit_bones[parent]
bone('root',(0,0,0),(0,0,.15));bone('hips',(0,0,.25),(0,0,.4),'root');bone('chest',(0,0,.4),(0,0,.7),'hips');bone('head',(0,0,.73),(0,0,1.15),'chest');bone('tail',(0,.18,.29),(0,.35,.5),'hips')
for side,s in [('L',1),('R',-1)]:
 bone('leg.'+side,(s*.19,0,.32),(s*.19,0,.13),'hips');bone('foot.'+side,(s*.19,0,.13),(s*.19,-.15,.08),'leg.'+side)
 bone('arm.'+side,(s*.31,0,.64),(s*.38,-.05,.43),'chest');bone('hand.'+side,(s*.38,-.05,.43),(s*.38,-.15,.36),'arm.'+side)
bpy.ops.object.mode_set(mode='OBJECT')
for o,b in parts:
 g=o.vertex_groups.new(name=b);g.add(list(range(len(o.data.vertices))),1,'REPLACE');mod=o.modifiers.new('Crew_skin','ARMATURE');mod.object=rig;o.parent=rig
# Join a single skinned mesh, preserving named material zones and weights.
bpy.ops.object.select_all(action='DESELECT')
for o,b in parts:o.select_set(True)
bpy.context.view_layer.objects.active=parts[0][0];bpy.ops.object.convert(target='MESH');bpy.ops.object.join();mesh=bpy.context.object;mesh.name='Pilot_skin'
mod=mesh.modifiers.new('Crew_skin','ARMATURE');mod.object=rig
rig.animation_data_create()
for name,end in [('idle',48),('walk',24),('interact',48)]:
 act=bpy.data.actions.new(name);rig.animation_data.action=act
 for f in range(1,end+2):
  p=(f-1)/end*2*math.pi
  for b in rig.pose.bones:b.rotation_mode='XYZ';b.rotation_euler=(0,0,0);b.location=(0,0,0)
  rig.pose.bones['chest'].rotation_euler.x=.018*math.sin(p)
  rig.pose.bones['head'].rotation_euler.z=.025*math.sin(p)
  rig.pose.bones['tail'].rotation_euler.y=.13*math.sin(p)
  if name=='walk':
   for side,s in [('L',1),('R',-1)]:
    rig.pose.bones['leg.'+side].rotation_euler.x=.36*s*math.sin(p)
    rig.pose.bones['foot.'+side].rotation_euler.x=-.15*s*math.sin(p)
    rig.pose.bones['arm.'+side].rotation_euler.x=-.24*s*math.sin(p)
   rig.pose.bones['hips'].location.y=.018*(1-math.cos(2*p))
  if name=='interact':
   reach=math.sin((f-1)/end*math.pi)**2
   rig.pose.bones['chest'].rotation_euler.x=.12*reach
   for side in ['L','R']:
    rig.pose.bones['arm.'+side].rotation_euler.x=-.85*reach
    rig.pose.bones['hand.'+side].rotation_euler.x=-.16*reach*math.sin(p*3)
   rig.pose.bones['head'].rotation_euler.x=.1*reach
  for b in rig.pose.bones:b.keyframe_insert('rotation_euler',frame=f);b.keyframe_insert('location',frame=f)
 track=rig.animation_data.nla_tracks.new();track.name=name;st=track.strips.new(name,1,act);st.action_frame_start=1;st.action_frame_end=end+1
rig.animation_data.action=None
for t in rig.animation_data.nla_tracks:t.mute=True
scene=bpy.context.scene;scene.render.engine='CYCLES';scene.cycles.samples=24;scene.render.resolution_x=480;scene.render.resolution_y=480;scene.render.resolution_percentage=100;scene.render.film_transparent=True;scene.render.image_settings.file_format='PNG';scene.render.fps=24
scene.world.color=(.3,.3,.3)
def point(o,target):o.rotation_euler=(Vector(target)-o.location).to_track_quat('-Z','Y').to_euler()
for loc,power,size in [((2,-3,4),450,4),((-3,-1,2),240,3),((0,3,3),500,3)]:
 bpy.ops.object.light_add(type='AREA',location=loc);o=bpy.context.object;o.data.energy=power;o.data.shape='DISK';o.data.size=size;point(o,(0,0,.7))
bpy.ops.object.camera_add(location=(2,-4,2));cam=bpy.context.object;scene.camera=cam;cam.data.type='ORTHO';cam.data.ortho_scale=1.85;point(cam,(0,0,.72))
scene.frame_start=1;scene.frame_end=49
bpy.ops.object.select_all(action='DESELECT');mesh.select_set(True);rig.select_set(True);bpy.context.view_layer.objects.active=rig
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(P,'pilot-v1.blend'))
bpy.ops.export_scene.gltf(filepath=os.path.join(P,'pilot-v1.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS',export_force_sampling=True)
for t in rig.animation_data.nla_tracks:t.mute=True
rig.animation_data.action=bpy.data.actions['idle'];scene.frame_set(1)
for label,loc in [('front',(0,-4,1.4)),('three-quarter',(2,-4,2)),('side',(4,0,1.4)),('back',(0,4,1.4))]:
 cam.location=loc;point(cam,(0,0,.72));scene.render.filepath=os.path.join(P,'pilot-'+label+'-v1.png');bpy.ops.render.render(write_still=True)
scene.render.resolution_x=320;scene.render.resolution_y=320;cam.location=(2,-4,2);point(cam,(0,0,.72))
for clip,end in [('idle',48),('walk',24),('interact',48)]:
 rig.animation_data.action=bpy.data.actions[clip]
 os.makedirs(os.path.join(P,clip),exist_ok=True)
 for f in range(1,end+1,2):
  scene.frame_set(f);scene.render.filepath=os.path.join(P,clip,f'{f:03}.png');bpy.ops.render.render(write_still=True)
print('PILOT_BUILD_COMPLETE')
