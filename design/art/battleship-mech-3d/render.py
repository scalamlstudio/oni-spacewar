import bpy, math, os
from mathutils import Vector
HERE=os.path.dirname(os.path.abspath(__file__))
scene=bpy.context.scene; rig=bpy.data.objects['MechRig']; cam=scene.camera
scene.render.resolution_x=256; scene.render.resolution_y=256; scene.cycles.samples=8
for t in rig.animation_data.nla_tracks: t.mute=True
def camera(angle):
    a=math.radians(angle); cam.location=(6*math.sin(a),-6*math.cos(a),4.5)
    cam.rotation_euler=(Vector((0,0,1.27))-cam.location).to_track_quat('-Z','Y').to_euler()
def shoulder(v):
    for o in bpy.data.objects:
        for prefix, name in [('Rounded','rounded'),('Layer ','layered'),('Shield','shield')]:
            if o.name.startswith(prefix): o.hide_render=(v!=name)
def render(path):
    scene.render.filepath=os.path.join(HERE,path); bpy.ops.render.render(write_still=True)
directions=[('s',0),('se',-45),('e',-90),('ne',-135),('n',180),('sw',45),('w',90),('nw',135)]
poses=[('idle','idle',1),('walk-1','walk',1),('walk-2','walk',7),('walk-3','walk',13),('walk-4','walk',19)]
os.makedirs(os.path.join(HERE,'renders'),exist_ok=True)
for look in ('grey','toon'):
    if look=='toon':
        # Quantized illumination creates discrete shaded bands without repainting frames.
        for mat in bpy.data.materials:
            if mat.name=='glow': continue
            value=mat.diffuse_color[0]; nodes=mat.node_tree.nodes; nodes.clear(); links=mat.node_tree.links
            out=nodes.new('ShaderNodeOutputMaterial'); emission=nodes.new('ShaderNodeEmission')
            geometry=nodes.new('ShaderNodeNewGeometry'); dot=nodes.new('ShaderNodeVectorMath'); dot.operation='DOT_PRODUCT'
            dot.inputs[1].default_value=Vector((.35,-.5,.8)).normalized()
            ramp=nodes.new('ShaderNodeValToRGB'); ramp.color_ramp.interpolation='CONSTANT'
            ramp.color_ramp.elements[0].position=0.0; ramp.color_ramp.elements[0].color=(value*.38,)*3+(1,)
            ramp.color_ramp.elements[1].position=.65; ramp.color_ramp.elements[1].color=(min(value*1.2,1),)*3+(1,)
            mid=ramp.color_ramp.elements.new(.25); mid.color=(value*.75,)*3+(1,)
            links.new(geometry.outputs['Normal'],dot.inputs[0]); links.new(dot.outputs['Value'],ramp.inputs['Fac'])
            links.new(ramp.outputs['Color'],emission.inputs['Color']); links.new(emission.outputs[0],out.inputs['Surface'])
    for direction, angle in directions:
        camera(angle)
        for name,action,frame in poses:
            rig.animation_data.action=bpy.data.actions[action]; scene.frame_set(frame)
            render('renders/%s-%s-%s.png'%(look,direction,name))
    if look=='grey':
        rig.animation_data.action=bpy.data.actions['idle']; scene.frame_set(1)
        for variant in ('rounded','layered','shield'):
            shoulder(variant)
            for direction,angle in [('front',0),('three-quarter',45),('back',180)]:
                camera(angle); render('renders/shoulder-%s-%s.png'%(variant,direction))
        shoulder('rounded')
