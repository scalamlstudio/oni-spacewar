import bpy, os
from mathutils import Vector
p=os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.open_mainfile(filepath=os.path.join(p,'mech_default_meshy_draft_v36.blend'))
rig=bpy.data.objects['MechRig']; mount=bpy.data.objects['backpack_mount']; pack=bpy.data.objects['backpack']
rig.data.pose_position='POSE'
tracks=list(rig.animation_data.nla_tracks)
assert set(t.name for t in tracks)=={'idle','fly','dash','fire','hit','down'}
assert mount.parent==rig and mount.parent_type=='BONE' and mount.parent_bone=='torso' and pack.parent==mount
for t in tracks: t.mute=True
reference=None
for t in tracks:
 t.mute=False
 for frame in (1,6,12,18,24):
  bpy.context.scene.frame_set(frame); bpy.context.view_layer.update()
  bone=rig.matrix_world @ rig.pose.bones['torso'].matrix
  rel=bone.inverted() @ mount.matrix_world
  packrel=mount.matrix_world.inverted() @ pack.matrix_world
  values=[v for row in rel for v in row]
  if reference is None: reference=values
  err=max(abs(a-b) for a,b in zip(reference,values))
  packerr=max(abs(packrel[i][j]-(1.0 if i==j else 0.0)) for i in range(4) for j in range(4))
  assert err<1e-5 and packerr<1e-5,(t.name,frame,err,packerr)
 print('PASS',t.name,'frames 1,6,12,18,24')
 t.mute=True
