import bpy, math, os
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v38.blend'))
rig=bpy.data.objects['MechRig']; rig.data.pose_position='REST'
for t in rig.animation_data.nla_tracks: t.mute=True
bpy.context.scene.frame_set(1); bpy.context.view_layer.update()
# Closed, deliberately faceted shin shells, one per leg.  A front inset is
# part of each shell's topology.  The old mesh remains underneath as the
# structural leg; this is a draft fitting for later separation into rigid parts.
def ring(cx, zc, wx, hz, cut, y):
 return [(cx+dx,y,zc+dz) for dx,dz in [(-wx+cut,-hz),(wx-cut,-hz),(wx,-hz+cut),(wx,hz-cut),(wx-cut,hz),(-wx+cut,hz),(-wx,hz-cut),(-wx,-hz+cut)]]
def plate(side):
 cx=side*.42; zc=-1.075
 rings=[ring(cx,zc,.205,.245,.055,-.35),ring(cx,zc,.225,.255,.065,-.58),ring(cx,zc,.185,.215,.045,-.70),ring(cx,zc+.015,.105,.105,.025,-.704),ring(cx,zc+.015,.075,.075,.018,-.683)]
 verts=[v for r in rings for v in r]; faces=[]; mats=[]
 faces.append(tuple(reversed(range(8)))); mats.append(0)
 for k in range(4):
  for i in range(8):
   j=(i+1)%8; faces.append((k*8+i,k*8+j,(k+1)*8+j,(k+1)*8+i)); mats.append(1 if k==3 else 0)
 faces.append(tuple(range(32,40))); mats.append(1)
 mesh=bpy.data.meshes.new('Faceted shin shell');mesh.from_pydata(verts,[],faces);mesh.update()
 o=bpy.data.objects.new('Shin armour '+('L' if side>0 else 'R'),mesh);bpy.context.collection.objects.link(o)
 for name in ('primary','secondary'): mesh.materials.append(bpy.data.materials[name])
 for poly,mi in zip(mesh.polygons,mats): poly.material_index=mi; poly.use_smooth=False
 o.parent=rig
 group=o.vertex_groups.new(name='leg.L' if side>0 else 'leg.R');group.add(list(range(len(verts))),1.0,'REPLACE')
 m=o.modifiers.new('Armature','ARMATURE');m.object=rig
 return o
for s in (-1,1):plate(s)
rig.data.pose_position='POSE'
for t in rig.animation_data.nla_tracks:t.mute=False
bpy.ops.object.select_all(action='DESELECT'); mount=bpy.data.objects['backpack_mount']
for o in bpy.context.scene.objects:
 if o==rig or o.parent==rig or o.parent==mount:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=os.path.join(p,'mech_default_meshy_draft_v39.glb'),export_format='GLB',use_selection=True,export_animations=True,export_animation_mode='NLA_TRACKS')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v39.blend'))
scene=bpy.context.scene;cam=scene.camera
for t in rig.animation_data.nla_tracks:t.mute=True
rig.data.pose_position='REST';scene.frame_set(1)
for n,loc in [('front',(0,-8,.15)),('threequarter',(-6,-8,1.2)),('side',(8,0,.15)),('back',(0,8,.15)),('rearquarter',(6,8,1.2))]:
 cam.location=loc;cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=os.path.join(p,'meshy-draft-v39-'+n+'.png');bpy.ops.render.render(write_still=True)
