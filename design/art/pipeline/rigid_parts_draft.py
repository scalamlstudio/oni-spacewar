"""Exploratory rigid-part build. Does not produce the production GLB.

Run with: blender --background --factory-startup --python rigid_parts_draft.py -- settings repo_root
"""
import bpy, bmesh, os, sys, tomllib
from mathutils import Vector
args = sys.argv[sys.argv.index('--') + 1:]
settings_path, root = args
with open(settings_path, 'rb') as f: cfg = tomllib.load(f)
bpy.ops.wm.open_mainfile(filepath=os.path.join(root, cfg['source']))
scene = bpy.context.scene
rig = bpy.data.objects[cfg['rig']]
rig.data.pose_position = 'REST'
for track in rig.animation_data.nla_tracks: track.mute = True
scene.frame_set(1)
bpy.context.view_layer.update()
# Keep existing shared root/torso/head/arm/leg names, extending the hierarchy.
bpy.ops.object.select_all(action='DESELECT')
rig.select_set(True); bpy.context.view_layer.objects.active = rig
bpy.ops.object.mode_set(mode='EDIT')
land = cfg['landmarks']
for side, sign in [('L', 1), ('R', -1)]:
    def point(name):
        p = list(land[name + '_L']); p[0] *= sign; return p
    for name, head, tail, parent in [
        ('forearm.'+side, point('elbow'), point('wrist'), 'arm.'+side),
        ('hand.'+side, point('wrist'), [sign*.86,-.25,-.68], 'forearm.'+side),
        ('shin.'+side, point('knee'), point('ankle'), 'leg.'+side),
        ('foot.'+side, point('ankle'), [sign*.4,-.5,-1.4], 'shin.'+side)]:
        b = rig.data.edit_bones.new(name); b.head = head; b.tail = tail
        b.parent = rig.data.edit_bones[parent]
bpy.ops.object.mode_set(mode='OBJECT')
# Bake each selected source in world coordinates, preserving materials, and clip
# with source-space planes. Cap newly cut boundary loops before joining pieces.
def clipped_piece(spec):
    source = bpy.data.objects[spec['name']]
    evaluated = source.evaluated_get(bpy.context.evaluated_depsgraph_get())
    mesh = bpy.data.meshes.new_from_object(evaluated, preserve_all_data_layers=True, depsgraph=bpy.context.evaluated_depsgraph_get())
    mesh.transform(evaluated.matrix_world)
    bm = bmesh.new(); bm.from_mesh(mesh)
    for axis, idx in [('x',0), ('y',1), ('z',2)]:
        if axis not in spec: continue
        for value, keep_above in [(spec[axis][0], True), (spec[axis][1], False)]:
            normal = Vector((0,0,0)); normal[idx] = 1
            co = Vector((0,0,0)); co[idx] = value
            result = bmesh.ops.bisect_plane(bm, geom=list(bm.verts)+list(bm.edges)+list(bm.faces),
                dist=1e-5, plane_co=co, plane_no=normal,
                clear_inner=keep_above, clear_outer=not keep_above)
            cut_edges = [e for e in result['geom_cut'] if isinstance(e, bmesh.types.BMEdge) and e.is_boundary]
            if cut_edges: bmesh.ops.holes_fill(bm, edges=cut_edges, sides=0)
    bm.to_mesh(mesh); bm.free(); mesh.update()
    if not mesh.polygons:
        bpy.data.meshes.remove(mesh); return None
    ob = bpy.data.objects.new('piece', mesh); bpy.context.collection.objects.link(ob)
    return ob
created = []
for name, part in cfg['parts'].items():
    pieces = [p for p in (clipped_piece(s) for s in part['sources']) if p]
    if not pieces: raise RuntimeError('Empty part: '+name)
    bpy.ops.object.select_all(action='DESELECT')
    for p in pieces: p.select_set(True)
    bpy.context.view_layer.objects.active = pieces[0]
    if len(pieces) > 1: bpy.ops.object.join()
    ob = pieces[0]; ob.name = name
    world = ob.matrix_world.copy(); ob.parent = rig; ob.parent_type = 'BONE'; ob.parent_bone = part['bone']; ob.matrix_world = world
    created.append(ob)
for ob in list(scene.objects):
    if ob.type == 'MESH' and ob not in created and ob.name != cfg['accessories']['backpack']:
        bpy.data.objects.remove(ob, do_unlink=True)
# Add low-poly nozzle rims and a shallow top inset to the existing accessory.
# Join them into the backpack mesh so the backpack_mount swap stays intact.
from mathutils import Matrix
from math import pi
pack=bpy.data.objects[cfg['accessories']['backpack']]
pack_world=pack.matrix_world.copy(); details=[]
for x in (-.19,.19):
    bpy.ops.mesh.primitive_torus_add(major_segments=16, minor_segments=6, major_radius=.095, minor_radius=.015)
    detail=bpy.context.object; detail.name='nozzle_rim_draft'
    detail.matrix_world=pack_world @ Matrix.Translation((x,.176,-.11)) @ Matrix.Rotation(pi/2,4,'X')
    detail.data.materials.append(bpy.data.materials['secondary']); details.append(detail)
bpy.ops.mesh.primitive_cube_add(size=1)
slot=bpy.context.object; slot.name='backpack_top_inset_draft'
slot.matrix_world=pack_world @ Matrix.Translation((0,.10,.16)) @ Matrix.Diagonal((.36,.025,.075,1))
slot.data.materials.append(bpy.data.materials['secondary']); details.append(slot)
bpy.ops.object.select_all(action='DESELECT')
pack.select_set(True)
for ob in details: ob.select_set(True)
bpy.context.view_layer.objects.active=pack
bpy.ops.object.join()

# Recessed articulated covers overlap cut faces as each limb rotates.
def joint_cover(name, center, scale, bone, segments=20, rings=12, material='secondary'):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=segments, ring_count=rings, location=center)
    ob = bpy.context.object; ob.name = name
    ob.scale = scale
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    ob.data.materials.append(bpy.data.materials[material])
    world = ob.matrix_world.copy(); ob.parent = rig; ob.parent_type = 'BONE'
    ob.parent_bone = bone; ob.matrix_world = world
    created.append(ob)

def armour_plate(name, front, bone):
    # Shallow polygonal plates sit across the cut rather than forming knobs.
    verts=front+[(x,y+.045,z) for x,y,z in front]
    faces=[(0,1,2,3),(7,6,5,4),(0,4,5,1),(1,5,6,2),(2,6,7,3),(3,7,4,0)]
    mesh=bpy.data.meshes.new(name+'_mesh'); mesh.from_pydata(verts,[],faces); mesh.update()
    bm=bmesh.new(); bm.from_mesh(mesh); bmesh.ops.recalc_face_normals(bm, faces=list(bm.faces)); bm.to_mesh(mesh); bm.free(); mesh.update()
    ob=bpy.data.objects.new(name,mesh); bpy.context.collection.objects.link(ob)
    ob.data.materials.append(bpy.data.materials['primary'])
    bevel=ob.modifiers.new('edge bevel','BEVEL'); bevel.width=.015; bevel.segments=2
    world=ob.matrix_world.copy(); ob.parent=rig; ob.parent_type='BONE'; ob.parent_bone=bone; ob.matrix_world=world
    created.append(ob)

def fitted_knee_plate(side, sign):
    # Project a small grid onto the actual thigh/shin/joint surface in rest
    # space. This avoids using the extrema of an entire leg as its local depth.
    bpy.context.view_layer.update()
    objects=[bpy.data.objects[n+'_'+side] for n in ('thigh','shin','joint_knee')]
    verts=[]
    for z in (-.79,-.86,-.93,-1.00):
        for x in (.28,.34,.40,.46,.52):
            origin=Vector((sign*x,-3,z)); hits=[]
            for obj in objects:
                inv=obj.matrix_world.inverted()
                ok,loc,normal,index=obj.ray_cast(inv@origin, inv.to_3x3()@Vector((0,1,0)))
                if ok: hits.append((obj.matrix_world@loc).y)
            if not hits: raise RuntimeError('Missing knee surface at '+str((side,x,z)))
            verts.append((sign*x,min(hits)-.008,z))
    # Soften abrupt depth jumps caused by switching between sampled parts.
    # The clamp keeps the plate in front of the sampled surface.
    for _ in range(2):
        before=list(verts); adjusted=[]
        for idx,(x,y,z) in enumerate(before):
            row,col=divmod(idx,5)
            near=[before[r*5+c][1] for r in range(max(0,row-1),min(4,row+2)) for c in range(max(0,col-1),min(5,col+2))]
            adjusted.append((x,min(y, .55*y+.45*sum(near)/len(near)),z))
        verts=adjusted
    faces=[]
    for row in range(3):
        for col in range(4):
            i=row*5+col; faces.append((i,i+1,i+6,i+5))
    mesh=bpy.data.meshes.new('fitted_knee_'+side+'_mesh'); mesh.from_pydata(verts,[],faces);mesh.update()
    bm=bmesh.new();bm.from_mesh(mesh);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces));bm.to_mesh(mesh);bm.free();mesh.update()
    ob=bpy.data.objects.new('fitted_knee_'+side,mesh);bpy.context.collection.objects.link(ob)
    ob.data.materials.append(bpy.data.materials['primary'])
    solid=ob.modifiers.new('thin armor','SOLIDIFY');solid.thickness=.012
    world=ob.matrix_world.copy();ob.parent=rig;ob.parent_type='BONE';ob.parent_bone='leg.'+side;ob.matrix_world=world
    created.append(ob)

joint_cover('joint_waist', (0,-.43,-.25), (.46,.46,.34), 'root', material='primary')
armour_plate('waist_seam_cap', [(-.20,-.93,-.19),(.20,-.93,-.19),(.16,-.90,-.31),(-.16,-.90,-.31)], 'root')
for side, sign in [('L',1), ('R',-1)]:
    armour_plate('waist_side_cap_'+side, [(sign*x,y,z) for x,y,z in [(.18,-.83,-.18),(.36,-.79,-.18),(.34,-.79,-.29),(.18,-.83,-.29)]], 'root')
for side, sign in [('L',1), ('R',-1)]:
    joint_cover('joint_knee_'+side, (sign*.40,-.38,-.93), (.22,.35,.26), 'leg.'+side, material='primary')
    fitted_knee_plate(side, sign)
    joint_cover('joint_ankle_'+side, (sign*.40,-.30,-1.30), (.15,.15,.15), 'shin.'+side)
    joint_cover('joint_elbow_'+side, (sign*.85,-.25,.02), (.14,.12,.16), 'arm.'+side)

# A shallow tapered chest plate echoes the central concept panel. It is
# attached to the torso bone and can be adjusted independently in this draft.
def chest_plate():
    front=[(-.25,-.99,.42),(.25,-.99,.42),(.15,-.83,.06),(-.15,-.83,.06)]
    verts=front+[(x,y+.035,z) for x,y,z in front]
    faces=[(0,1,2,3),(7,6,5,4),(0,4,5,1),(1,5,6,2),(2,6,7,3),(3,7,4,0)]
    mesh=bpy.data.meshes.new('chest_plate_mesh'); mesh.from_pydata(verts,[],faces); mesh.update()
    ob=bpy.data.objects.new('chest_plate_draft',mesh); bpy.context.collection.objects.link(ob)
    ob.data.materials.append(bpy.data.materials['primary'])
    bevel=ob.modifiers.new('edge bevel','BEVEL'); bevel.width=.018; bevel.segments=2
    world=ob.matrix_world.copy(); ob.parent=rig; ob.parent_type='BONE'; ob.parent_bone='torso'; ob.matrix_world=world
    created.append(ob)
chest_plate()

# Split lit surfaces into overlay nodes above a dark lens, and animate a morph
# to collapse each overlay during the down clip. This uses standard glTF morph
# animation rather than relying on a material-animation extension.
dark = bpy.data.materials.new('powered_off_lens'); dark.diffuse_color=(.035,.055,.065,1)
dark.use_nodes=True
bsdf=dark.node_tree.nodes.get('Principled BSDF'); bsdf.inputs['Base Color'].default_value=(.035,.055,.065,1)
glow_overlays=[]
for original in (bpy.data.objects['head'], bpy.data.objects[cfg['accessories']['backpack']]):
    glow_indices={i for i,m in enumerate(original.data.materials) if m and m.name=='glow'}
    if not glow_indices: raise RuntimeError('No glow slot on '+original.name)
    overlay=original.copy(); overlay.data=original.data.copy(); bpy.context.collection.objects.link(overlay)
    overlay.name='Visor' if original.name=='head' else 'glow_overlay_backpack'
    bm=bmesh.new(); bm.from_mesh(overlay.data)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index not in glow_indices], context='FACES')
    loose=[v for v in bm.verts if not v.link_faces]
    if loose: bmesh.ops.delete(bm, geom=loose, context='VERTS')
    bm.to_mesh(overlay.data); bm.free(); overlay.data.update()
    # Offset lit lenses toward the viewer-facing side of their backing.
    for v in overlay.data.vertices: v.co.y += (-.015 if original.name == 'head' else .015)
    if not overlay.data.polygons: raise RuntimeError('No glow faces on '+original.name)
    for index in glow_indices: original.data.materials[index]=dark
    # The dark lens is slightly recessed to avoid coplanar overlap.
    ids={v for f in original.data.polygons if f.material_index in glow_indices for v in f.vertices}
    for i in ids: original.data.vertices[i].co -= original.data.vertices[i].normal * .002
    overlay.shape_key_add(name='Basis')
    off=overlay.shape_key_add(name='powered_off')
    center=sum((v.co for v in overlay.data.vertices), Vector())/len(overlay.data.vertices)
    for v in off.data: v.co=center
    off.value=0
    glow_overlays.append(overlay); created.append(overlay)

# Shared clips authored on the rigid hierarchy. Rotations are small enough
# that armour remains engaged; all parts move from their actual joint pivots.
for t in list(rig.animation_data.nla_tracks):
    rig.animation_data.nla_tracks.remove(t)
for name in ('idle','fly','dash','fire','hit','down'):
    action=bpy.data.actions.new(name+'_rigid_draft')
    rig.animation_data.action=action
    frames=(1,6,11) if name=='hit' else (1,48,96) if name=='down' else (1,12,24)
    for frame in frames:
        for pose in rig.pose.bones:
            pose.rotation_mode='XYZ'; pose.rotation_euler=(0,0,0)
        mid=frame==frames[1]
        if name=='idle':
            rig.pose.bones['torso'].rotation_euler.x=.015 if mid else -.015
            rig.pose.bones['arm.L'].rotation_euler.x=.02 if mid else -.02
            rig.pose.bones['arm.R'].rotation_euler.x=.02 if mid else -.02
        if name in ('fly','dash','hit'):
            rig.pose.bones['torso'].rotation_euler.x=.08 if name!='dash' else .18
            for side in ('L','R'):
                rig.pose.bones['arm.'+side].rotation_euler.x=-.10 if name!='dash' else -.25
                rig.pose.bones['forearm.'+side].rotation_euler.x=-.06
                rig.pose.bones['leg.'+side].rotation_euler.x=.08 if name!='dash' else .16
                rig.pose.bones['shin.'+side].rotation_euler.x=.05
        if name=='fire' and mid:
            rig.pose.bones['arm.R'].rotation_euler.x=-.32
            rig.pose.bones['forearm.R'].rotation_euler.x=-.16
            rig.pose.bones['torso'].rotation_euler.x=-.04
        if name=='hit' and mid:
            rig.pose.bones['torso'].rotation_euler.x=-.12
            for side in ('L','R'):
                rig.pose.bones['arm.'+side].rotation_euler.x=-.35
                rig.pose.bones['forearm.'+side].rotation_euler.x=-.20
        if name=='down':
            rig.pose.bones['root'].rotation_euler.y=(frame-1)/95*.45
            rig.pose.bones['torso'].rotation_euler.x=-.06
            rig.pose.bones['arm.L'].rotation_euler.x=.12
            rig.pose.bones['arm.R'].rotation_euler.x=.08
            rig.pose.bones['leg.L'].rotation_euler.x=.10
            rig.pose.bones['leg.R'].rotation_euler.x=-.08
            rig.pose.bones['shin.L'].rotation_euler.x=.12
            rig.pose.bones['shin.R'].rotation_euler.x=.08
        for pose in rig.pose.bones:
            pose.keyframe_insert(data_path='rotation_euler',frame=frame,group=pose.name)
    track=rig.animation_data.nla_tracks.new(); track.name=name
    track.strips.new(name,1,action); rig.animation_data.action=None
# Every clip explicitly resets the glow morph, so transitions out of down
# cannot leave a stale powered-off weight in an animation player.
for overlay in glow_overlays:
    key=overlay.data.shape_keys
    key.animation_data_create()
    off=key.key_blocks['powered_off']
    for rig_track in rig.animation_data.nla_tracks:
        key.animation_data.action = bpy.data.actions.new(overlay.name+'_'+rig_track.name)
        end=max(2, int(round(max(strip.frame_end for strip in rig_track.strips))))
        for frame in (1,end):
            off.value=1 if rig_track.name=='down' else 0
            off.keyframe_insert(data_path='value',frame=frame)
        action=key.animation_data.action; key.animation_data.action=None
        track=key.animation_data.nla_tracks.new(); track.name=rig_track.name
        track.strips.new(rig_track.name,1,action); track.mute=True
    off.value=0
for pose in rig.pose.bones: pose.rotation_euler = (0,0,0)
rig.data.pose_position = 'POSE'
# All six clips are provisional rigid-joint motions.
for track in rig.animation_data.nla_tracks: track.mute = True
scene.frame_set(1)
# Fit the authored geometry around the simulation pivot. Scale is derived from
# the rest-pose height and radius rather than baking a mech-specific constant.
rig.data.pose_position='REST'
for overlay in glow_overlays:
    for t in overlay.data.shape_keys.animation_data.nla_tracks: t.mute=True
    overlay.data.shape_keys.key_blocks['powered_off'].value=0
bpy.context.view_layer.update()
deps=bpy.context.evaluated_depsgraph_get()
points=[]
for ob in created + [bpy.data.objects[cfg['accessories']['backpack']]]:
    ev=ob.evaluated_get(deps); mesh=ev.to_mesh()
    points.extend(ev.matrix_world @ v.co for v in mesh.vertices)
    ev.to_mesh_clear()
height=max(p.z for p in points)-min(p.z for p in points)
radius=max(p.length for p in points)
# Leave 2 cm of radius headroom for the configurable pivot offset.
factor=min(cfg['target_height_m']/height, (cfg['hit_radius_m']*1.2-.02)/radius)
rig.scale=(factor,)*3
rig.location=cfg['pivot_adjustment']
bpy.context.view_layer.update()
print('REST FIT', 'height',height,'radius',radius,'factor',factor)
rig.data.pose_position='POSE'
bpy.ops.object.select_all(action='DESELECT')
rig.select_set(True)
for ob in created: ob.select_set(True)
mount = bpy.data.objects['backpack_mount']; mount.select_set(True)
bpy.data.objects[cfg['accessories']['backpack']].select_set(True)
bpy.context.view_layer.objects.active = rig
out = os.path.join(root,'design/art/pipeline')
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out,'mech-rigid-parts-v23-draft.blend'))
bpy.ops.export_scene.gltf(filepath=os.path.join(out,'mech-rigid-parts-v23-draft.glb'), export_format='GLB', use_selection=True, export_animations=True, export_animation_mode='NLA_TRACKS')
rig.data.pose_position = 'REST'
for overlay in glow_overlays:
    for shape_track in overlay.data.shape_keys.animation_data.nla_tracks: shape_track.mute=True
    overlay.data.shape_keys.key_blocks['powered_off'].value=0
bpy.context.view_layer.update()
for name, loc in [('front',(0,-8,.15)),('back',(0,8,.15)),('threequarter',(-6,-8,1.2))]:
    scene.camera.location=loc
    scene.camera.rotation_euler=(-scene.camera.location).to_track_quat('-Z','Y').to_euler()
    scene.render.filepath=os.path.join(out,'mech-rigid-parts-v23-draft-'+name+'.png')
    bpy.ops.render.render(write_still=True)
print('PARTS', [(p.name,len(p.data.polygons),p.parent_bone) for p in created])
# Stress views are a diagnostic only: these are still the source's old clips.
rig.data.pose_position = 'POSE'
for track in rig.animation_data.nla_tracks: track.mute = True
for track in rig.animation_data.nla_tracks:
    if track.name not in ('hit','down'): continue
    track.mute = False
    for overlay in glow_overlays:
        for shape_track in overlay.data.shape_keys.animation_data.nla_tracks: shape_track.mute = shape_track.name != track.name
        if track.name != 'down': overlay.data.shape_keys.key_blocks['powered_off'].value=0
    scene.frame_set(6 if track.name == 'hit' else 48); bpy.context.view_layer.update()
    for name, loc in [('front',(0,-8,.15)),('back',(0,8,.15)),('threequarter',(-6,-8,1.2))]:
        scene.camera.location=loc
        scene.camera.rotation_euler=(-scene.camera.location).to_track_quat('-Z','Y').to_euler()
        scene.render.filepath=os.path.join(out,'mech-rigid-parts-v23-draft-'+track.name+'-'+name+'.png')
        bpy.ops.render.render(write_still=True)
    track.mute = True
