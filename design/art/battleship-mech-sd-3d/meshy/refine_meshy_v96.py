import bpy, os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v95.blend'))
rig=bpy.data.objects['MechRig'];rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks:t.mute=True
bpy.context.scene.frame_set(1)
for side in ('L','R'):bpy.data.objects.remove(bpy.data.objects['Rounded shoulder upper '+side],do_unlink=True)
primary=bpy.data.materials['primary']
# A gently curved, tapered six-sided pauldron over the existing lower armour.
outline=[(.58,-.45),(.68,-.58),(1.03,-.55),(1.23,-.34),(1.18,-.05),(.69,.09)]
for side,sign in [('L',1),('R',-1)]:
 verts=[]
 for dz in (0,.30):
  for x,y in outline:
   z=.56-.23*(x-.75)+dz
   verts.append((sign*x,y,z))
 faces=[tuple(reversed(range(6))),tuple(range(6,12))]
 for i in range(6):j=(i+1)%6;faces.append((i,j,j+6,i+6))
 if sign<0:faces=[tuple(reversed(f)) for f in faces]
 mesh=bpy.data.meshes.new('Contoured shoulder mesh '+side);mesh.from_pydata(verts,[],faces);mesh.update()
 ob=bpy.data.objects.new('Contoured shoulder shell '+side,mesh);bpy.context.collection.objects.link(ob)
 bpy.context.view_layer.objects.active=ob;ob.select_set(True)
 bevel=ob.modifiers.new('Soft armour edges','BEVEL');bevel.width=.065;bevel.segments=3
 bpy.ops.object.modifier_apply(modifier=bevel.name)
 for face in ob.data.polygons:face.use_smooth=True
 ob.data.materials.append(primary);ob.parent=rig
 group=ob.vertex_groups.new(name='arm.'+side);group.add(list(range(len(ob.data.vertices))),1,'REPLACE')
 mod=ob.modifiers.new('Armature','ARMATURE');mod.object=rig;ob.select_set(False)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT');mount=bpy.data.objects['backpack_mount']
for ob in bpy.context.scene.objects:
 if ob==rig or ob.parent==rig or ob.parent==mount:ob.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v96.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v96.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v96-'+n+'.png');bpy.ops.render.render(write_still=True)
