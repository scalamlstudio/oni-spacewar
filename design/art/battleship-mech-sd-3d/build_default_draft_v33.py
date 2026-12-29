import bpy, math, os
from mathutils import Vector
out=os.path.dirname(os.path.abspath(__file__)); variant='default-draft-v33'
source=open(os.path.join(out,'build.py')).read()
# Reuse the established rig and skinning helpers.
exec(source[source.index("bpy.ops.object.select_all"):source.index("# body")])
def plate(n, points, front, back, zone, bone, bevel=.025):
    verts=[(x,front,z) for x,z in points]+[(x,back,z) for x,z in points]
    k=len(points); faces=[tuple(reversed(range(k))),tuple(range(k,2*k))]
    faces += [(i,(i+1)%k,(i+1)%k+k,i+k) for i in range(k)]
    mesh=bpy.data.meshes.new(n); mesh.from_pydata(verts,[],faces); mesh.update()
    ob=bpy.data.objects.new(n,mesh); bpy.context.collection.objects.link(ob)
    if bevel:
        bpy.context.view_layer.objects.active=ob; ob.select_set(True)
        mod=ob.modifiers.new('Edge bevel','BEVEL'); mod.width=bevel; mod.segments=2
        bpy.ops.object.modifier_apply(modifier=mod.name); ob.select_set(False)
    return finish(ob,n,zone,bone)
# Helmet: large angular shell, framed luminous chevron and cat ears.
# Faceted helmet shell with broad rear plate and sloping crown.
rings=[(.51,.38,.31),(.66,.53,.45),(.94,.60,.51),(1.16,.54,.47),(1.31,.37,.34),(1.36,.18,.16)]
verts=[]; faces=[]; segments=32
for z,rx,ry in rings:
    for i in range(segments):
        a=2*math.pi*i/segments
        verts.append((rx*math.cos(a),.045+ry*math.sin(a),z))
for j in range(len(rings)-1):
    for i in range(segments):
        n=(i+1)%segments; faces.append((j*segments+i,j*segments+n,(j+1)*segments+n,(j+1)*segments+i))
faces += [tuple(reversed(range(segments))),tuple((len(rings)-1)*segments+i for i in range(segments))]
mesh=bpy.data.meshes.new('Faceted helmet shell'); mesh.from_pydata(verts,[],faces); mesh.update()
shell=bpy.data.objects.new('Faceted helmet shell',mesh); bpy.context.collection.objects.link(shell)
bpy.context.view_layer.objects.active=shell; shell.select_set(True)
mod=shell.modifiers.new('Soft plate edges','BEVEL'); mod.width=.025; mod.segments=2
bpy.ops.object.modifier_apply(modifier=mod.name)
for face in shell.data.polygons: face.use_smooth=True
finish(shell,'Faceted helmet shell','secondary','head'); shell.select_set(False)
# Curved quad-grid brow: narrow central V, receding temples and an arched crown.
verts=[]; faces=[]; cols=16; rows=6
for j in range(rows+1):
    t=j/rows
    for i in range(cols+1):
        x=-.55+1.10*i/cols; u=abs(x)/.55
        bottom=.82+.20*u; top=1.32-.14*u*u
        z=bottom*(1-t)+top*t
        y=-.55+.17*u*u+.12*t-.03*math.sin(math.pi*t)
        verts.append((x,y,z))
for j in range(rows):
    for i in range(cols):
        a=j*(cols+1)+i; faces.append((a,a+1,a+cols+2,a+cols+1))
mesh=bpy.data.meshes.new('Curved brow'); mesh.from_pydata(verts,[],faces); mesh.update()
ob=bpy.data.objects.new('Curved brow',mesh); bpy.context.collection.objects.link(ob)
bpy.context.view_layer.objects.active=ob; ob.select_set(True)
solid=ob.modifiers.new('Shell thickness','SOLIDIFY'); solid.thickness=.055; bpy.ops.object.modifier_apply(modifier=solid.name)
bevel=ob.modifiers.new('Rounded edges','BEVEL'); bevel.width=.018; bevel.segments=3; bpy.ops.object.modifier_apply(modifier=bevel.name)
for face in ob.data.polygons: face.use_smooth=True
finish(ob,'Curved brow','primary','head'); ob.select_set(False)
plate('Visor frame',[(-.46,.93),(0,.76),(.46,.93),(.43,.70),(.24,.57),(-.24,.57),(-.43,.70)],-.56,-.47,'accent','head',.015)
plate('Visor light',[(-.38,.86),(0,.72),(.38,.86),(.34,.75),(.20,.66),(-.20,.66),(-.34,.75)],-.57,-.55,'glow','head',.008)
plate('Jaw',[(-.47,.72),(-.30,.59),(-.19,.53),(.19,.53),(.30,.59),(.47,.72),(.40,.52),(.23,.45),(-.23,.45),(-.40,.52)],-.46,-.25,'secondary','head',.045)
box('Chin',(0,-.50,.53),(.23,.16,.15),'primary','head',.025)

plate('Central crown',[(-.11,1.35),(.11,1.35),(.14,1.15),(.09,1.09),(-.09,1.09),(-.14,1.15)],-.405,-.32,'secondary','head',.02)
for s in [-1,1]:
    # Sculpt a tapered, softly bevelled ear shell with an inset inner triangle.
    points=[(s*.19,1.13),(s*.23,1.36),(s*.52,1.64),(s*.57,1.62),(s*.60,1.35),(s*.58,1.13)]
    ear=plate('Cat ear shell',points,-.19,.15,'primary','head',.025)
    # Taper ear depth toward the tip as well as its width.
    for v in ear.data.vertices:
        t=max(0,min(1,(v.co.z-1.14)/.48))
        v.co.y=-.02+(v.co.y+.02)*(1-.78*t)
    ear.data.update()
    inner=plate('Cat ear inner',[(s*.28,1.20),(s*.30,1.35),(s*.51,1.56),(s*.53,1.35),(s*.51,1.20)],-.212,-.185,'accent','head',.018)
    for v in inner.data.vertices:
        t=max(0,min(1,(v.co.z-1.14)/.48))
        v.co.y=-.02+(v.co.y+.02)*(1-.78*t)-.012
    inner.data.update()
    box('Helmet side',(s*.53,-.035,.76),(.24,.56,.32),'secondary','head',.07)
    box('Helmet side inset',(s*.665,-.05,.77),(.025,.29,.16),'accent','head',.01)
# Raised rear helmet band and side cheek plates follow the turnaround.

for s in [-1,1]:
    box('Cheek armor',(s*.44,-.345,.66),(.22,.18,.22),'secondary','head',.045)
    cyl('Cheek stud',(s*.43,-.445,.62),.045,.025,'accent','head')
# Trapezoid torso, stacked chest and skirt.
plate('Chest core',[(-.65,.43),(-.51,.53),(.51,.53),(.65,.43),(.54,-.12),(.36,-.30),(-.36,-.30),(-.54,-.12)],-.38,.46,'secondary','torso',.06)
plate('Chest plate',[(-.38,.39),(.38,.39),(.29,-.13),(.18,-.22),(-.18,-.22),(-.29,-.13)],-.40,-.31,'primary','torso')
plate('Breast shield border',[(-.34,.36),(.34,.36),(.27,.17),(.19,-.18),(.12,-.23),(-.12,-.23),(-.19,-.18),(-.27,.17)],-.45,-.39,'secondary','torso',.025)
plate('Breast shield',[(-.28,.32),(.28,.32),(.22,.17),(.16,-.15),(.11,-.19),(-.11,-.19),(-.16,-.15),(-.22,.17)],-.49,-.45,'primary','torso',.03)
box('Pelvis',(0,0,-.38),(.70,.54,.30),'secondary','root',.06)
plate('Center skirt',[(-.17,-.33),(.17,-.33),(.19,-.69),(.12,-.75),(-.12,-.75),(-.19,-.69)],-.37,-.24,'primary','root')
for s in [-1,1]:
    side='arm.L' if s>0 else 'arm.R'; leg='leg.L' if s>0 else 'leg.R'
    box('Chest vent',(s*.44,-.35,.09),(.17,.07,.25),'accent','torso',.015)
    for z in [0,.08,.16]: box('Chest vent slat',(s*.44,-.395,z),(.12,.02,.018),'secondary','torso',.004)
    sphere('Shoulder joint',(s*.65,0,.35),(.25,.29,.25),'accent',side)
    plate('Upper arm',[(s*.55,.28),(s*.70,.34),(s*.95,.28),(s*1.00,.08),(s*.91,-.07),(s*.66,-.06),(s*.57,.03)],-.30,.29,'secondary',side,.065)
    plate('Shoulder cap',[(s*.46,.43),(s*.57,.62),(s*.76,.72),(s*1.06,.61),(s*1.22,.39),(s*1.13,.33),(s*.79,.46),(s*.56,.34)],-.35,.30,'primary',side,.045)
    box('Shoulder lower rim',(s*.75,.01,.29),(.59,.62,.14),'secondary',side,.035,rot=(0,s*.10,s*-.16))
    plate('Shoulder fascia',[(s*.56,.43),(s*.62,.54),(s*.75,.59),(s*.96,.53),(s*1.02,.44),(s*.80,.49),(s*.62,.38)],-.39,-.35,'primary',side,.012)
    plate('Gauntlet',[(s*.62,-.12),(s*.70,-.02),(s*.98,-.04),(s*1.12,-.18),(s*1.12,-.43),(s*1.02,-.53),(s*.72,-.50),(s*.61,-.40)],-.46,.42,'primary',side,.075)
    box('Gauntlet cuff',(s*.87,-.01,-.51),(.48,.50,.14),'secondary',side,.035)
    plate('Gauntlet armor',[(s*.67,-.14),(s*.74,-.08),(s*.96,-.09),(s*1.06,-.19),(s*1.05,-.32),(s*.72,-.34),(s*.66,-.28)],-.43,-.39,'primary',side,.025)
    box('Gauntlet inset',(s*.87,-.45,-.21),(.20,.025,.14),'secondary',side,.012)
    box('Fist palm',(s*.87,-.02,-.60),(.40,.43,.30),'accent',side,.09)
    for dx in [-.15,-.05,.05,.15]:
        box('Finger knuckle',(s*.87+dx,-.27,-.59),(.09,.15,.14),'secondary',side,.035,rot=(.32,0,0))
        box('Finger tip',(s*.87+dx,-.20,-.69),(.09,.18,.11),'primary',side,.035,rot=(.85,0,0))
    box('Armored thumb',(s*.66,-.25,-.64),(.17,.24,.17),'secondary',side,.05,rot=(.25,s*.35,s*.18))
    box('Hip skirt',(s*.37,-.23,-.48),(.34,.29,.34),'primary','root',.04,rot=(0,s*.12,0))
    box('Hip inset',(s*.37,-.39,-.50),(.20,.04,.15),'accent','root',.015)
    plate('Thigh',[(s*.10,-.53),(s*.19,-.45),(s*.52,-.46),(s*.65,-.56),(s*.64,-.82),(s*.54,-.92),(s*.17,-.91),(s*.10,-.81)],-.43,.43,'secondary',leg,.075)
    box('Knee guard',(s*.39,-.27,-.84),(.40,.18,.30),'primary',leg,.035)
    box('Knee inset',(s*.39,-.37,-.85),(.21,.025,.15),'accent',leg,.012)
    plate('Shin armor',[(s*.16,-.93),(s*.25,-.86),(s*.53,-.87),(s*.65,-.99),(s*.65,-1.22),(s*.55,-1.29),(s*.20,-1.29),(s*.13,-1.19)],-.42,.40,'primary',leg,.075)
    box('Shin side plate',(s*.64,-.01,-1.09),(.20,.62,.34),'secondary',leg,.045)
    box('Ankle',(s*.40,-.03,-1.29),(.48,.52,.16),'secondary',leg,.025)
    plate('Foot',[(s*-.04,-1.48),(s*.01,-1.27),(s*.14,-1.12),(s*.62,-1.12),(s*.76,-1.27),(s*.82,-1.48)],-.76,.53,'secondary',leg,.085)
    plate('Toe armor',[(s*.03,-1.46),(s*.09,-1.30),(s*.20,-1.23),(s*.60,-1.23),(s*.71,-1.32),(s*.75,-1.46)],-.79,-.67,'primary',leg,.055)
    box('Toe vent',(s*.40,-.81,-1.39),(.29,.025,.08),'accent',leg,.01)
# Fitted overlapping rear hip and calf plates.
for side in [-1,1]:
    leg='leg.L' if side>0 else 'leg.R'
    plate('Rear upper hip armor',[(side*.18,-.33),(side*.46,-.31),(side*.53,-.46),(side*.43,-.52),(side*.20,-.48)],.43,.34,'secondary','root',.025)
    plate('Rear calf overlay',[(side*.20,-.91),(side*.51,-.91),(side*.58,-1.07),(side*.53,-1.18),(side*.21,-1.18)],.39,.30,'secondary',leg,.035)
# Overlapping rear skirt plates and calf shells add depth to the rear silhouette.
for s in [-1,1]:
    leg='leg.L' if s>0 else 'leg.R'
    plate('Rear skirt panel',[(s*.18,-.34),(s*.48,-.32),(s*.58,-.58),(s*.46,-.68),(s*.20,-.62)],.38,.25,'primary','root',.025)
    box('Rear skirt inset',(s*.37,.405,-.52),(.20,.04,.12),'secondary','root',.012)
    box('Rear calf shell',(s*.40,.26,-1.06),(.46,.20,.41),'primary',leg,.06)
    box('Rear heel',(s*.40,.24,-1.38),(.53,.28,.20),'secondary',leg,.045)
    box('Front toe inset',(s*.40,-.835,-1.39),(.22,.025,.045),'secondary',leg,.006)
    for z in [-1.38,-1.40]:
        box('Toe vent slat',(s*.40,-.855,z),(.19,.012,.009),'accent',leg,.002)
# Compact pack and two short round nozzles.
box('Rear waist armor',(0,.35,-.43),(1.02,.24,.38),'primary','root',.045)
box('Backpack',(0,.47,.20),(.72,.32,.52),'secondary','torso',.055)
box('Backpack upper',(0,.64,.32),(.62,.08,.19),'primary','torso',.025)
box('Backpack vent',(0,.69,.35),(.38,.02,.07),'accent','torso',.008)
for s in [-1,1]:
    cyl('Thruster rim',(s*.18,.66,.02),.15,.14,'secondary','torso')
    cyl('Thruster recess',(s*.18,.75,.02),.11,.04,'accent','torso')
    cyl('Thruster light',(s*.18,.776,.02),.075,.018,'glow','torso')

# Crown follows the skull from forehead to back, with overlapping shell bands.
# Continuous curved crown band follows the helmet from forehead to rear.
verts=[]; faces=[]
path=[(-.39,1.17),(-.33,1.25),(-.21,1.31),(-.08,1.36),(.12,1.36),(.25,1.33),(.36,1.29),(.46,1.22),(.54,1.10),(.59,.96),(.57,.84)]
for y,z in path:
    z += .045 if z > 1.20 else .012
    y += .015 if y > .30 else 0
    verts.extend([(-.105,y,z),(.105,y,z)])
for i in range(len(path)-1): faces.append((2*i,2*i+1,2*i+3,2*i+2))
mesh=bpy.data.meshes.new('Crown band'); mesh.from_pydata(verts,[],faces); mesh.update()
ob=bpy.data.objects.new('Crown band',mesh); bpy.context.collection.objects.link(ob)
bpy.context.view_layer.objects.active=ob; ob.select_set(True)
mod=ob.modifiers.new('Thickness','SOLIDIFY'); mod.thickness=.045; bpy.ops.object.modifier_apply(modifier=mod.name)
mod=ob.modifiers.new('Rounded edge','BEVEL'); mod.width=.025; mod.segments=3; bpy.ops.object.modifier_apply(modifier=mod.name)
finish(ob,'Crown band','primary','head'); ob.select_set(False)
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    plate('Helmet temple band',[(side*.38,1.15),(side*.51,1.07),(side*.56,.91),(side*.53,.76),(side*.43,.73)],-.46,-.30,'secondary','head',.035)
    plate('Gauntlet layered cuff',[(side*.63,-.33),(side*.69,-.28),(side*1.06,-.30),(side*1.14,-.36),(side*1.10,-.48),(side*.68,-.47)],-.46,-.37,'secondary',arm,.035)
    plate('Gauntlet bevel face',[(side*.70,-.13),(side*.77,-.07),(side*.99,-.10),(side*1.06,-.19),(side*1.03,-.30),(side*.71,-.29)],-.46,-.42,'primary',arm,.028)
    plate('Shin layered face',[(side*.17,-1.03),(side*.24,-.94),(side*.53,-.94),(side*.61,-1.02),(side*.60,-1.17),(side*.54,-1.23),(side*.21,-1.23),(side*.16,-1.17)],-.44,-.36,'secondary',leg,.045)
    plate('Shin lower overlapping plate',[(side*.19,-1.11),(side*.59,-1.11),(side*.61,-1.23),(side*.54,-1.29),(side*.21,-1.29),(side*.17,-1.23)],-.48,-.42,'primary',leg,.032)
    plate('Rear skirt lower overlap',[(side*.20,-.48),(side*.48,-.46),(side*.56,-.61),(side*.48,-.72),(side*.22,-.68)],.47,.38,'secondary','root',.04)
    plate('Rear shin overlapping plate',[(side*.19,-1.03),(side*.55,-1.03),(side*.60,-1.15),(side*.55,-1.26),(side*.20,-1.26)],.43,.34,'secondary',leg,.04)


# Additional shaped surface layers tie the ear bases into the helmet and broaden the gauntlet faces.
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    plate('Ear root armor',[(side*.25,1.12),(side*.29,1.27),(side*.50,1.26),(side*.57,1.11),(side*.50,1.03),(side*.31,1.04)],-.27,.03,'secondary','head',.05)
    plate('Shoulder upper crest',[(side*.51,.48),(side*.62,.63),(side*.79,.68),(side*1.07,.58),(side*1.18,.45),(side*1.09,.39),(side*.79,.50),(side*.60,.39)],-.40,-.32,'primary',arm,.035)
    plate('Gauntlet outer shell',[(side*.65,-.14),(side*.73,-.07),(side*.99,-.09),(side*1.13,-.19),(side*1.15,-.35),(side*1.07,-.46),(side*.71,-.44),(side*.62,-.35)],-.49,-.42,'primary',arm,.045)
    plate('Gauntlet outer inset',[(side*.73,-.16),(side*.79,-.12),(side*.99,-.14),(side*1.06,-.21),(side*1.05,-.30),(side*.74,-.31)],-.51,-.48,'secondary',arm,.018)


for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    plate('Temple crown panel',[(side*.30,1.23),(side*.39,1.22),(side*.51,1.14),(side*.54,1.01),(side*.48,.98),(side*.38,1.12)],-.40,-.26,'primary','head',.035)
    # Outer ankle and heel plates increase the lower-leg volume in profile.
    box('Arm outside side armor',(side*1.08,0,-.25),(.17,.54,.28),'secondary',arm,.065)
    box('Shin outside side armor',(side*.61,0,-1.08),(.19,.65,.34),'secondary',leg,.055)
    box('Heel block',(side*.40,.30,-1.38),(.53,.32,.19),'primary',leg,.04)


for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    # Cap and cuff armor follow the outward splay of the limb.
    plate('Beveled outer wrist band',[(side*.66,-.35),(side*.72,-.29),(side*1.08,-.31),(side*1.16,-.40),(side*1.09,-.49),(side*.70,-.48)],-.51,-.45,'secondary',arm,.04)
    plate('Ankle forward armor',[(side*.14,-1.22),(side*.22,-1.16),(side*.54,-1.16),(side*.64,-1.22),(side*.64,-1.30),(side*.14,-1.30)],-.47,-.35,'primary',leg,.035)



# Raised rear helmet plates, broad knee shells and layered gauntlet side armor.
# Rear shell accent follows the slope of the faceted helmet instead of a flat slab.
verts=[]; faces=[]
# Grid conforms across the rounded rear shell, instead of bridging it as a flat slab.
rear_rows=[(.70,.46,.28),(.82,.50,.36),(.95,.54,.39),(1.08,.50,.37),(1.20,.42,.30),(1.28,.32,.20)]
cols=12
for z,y,w in rear_rows:
    for i in range(cols+1):
        u=2*i/cols-1
        verts.append((w*u, y-.115*u*u, z-.025*u*u))
for j in range(len(rear_rows)-1):
    for i in range(cols):
        a=j*(cols+1)+i; faces.append((a,a+1,a+cols+2,a+cols+1))
mesh=bpy.data.meshes.new('Rear shell panel'); mesh.from_pydata(verts,[],faces); mesh.update()
ob=bpy.data.objects.new('Rear shell panel',mesh); bpy.context.collection.objects.link(ob)
bpy.context.view_layer.objects.active=ob; ob.select_set(True)
mod=ob.modifiers.new('Plate thickness','SOLIDIFY'); mod.thickness=.018; bpy.ops.object.modifier_apply(modifier=mod.name)
for face in ob.data.polygons: face.use_smooth=True
finish(ob,'Rear shell panel','primary','head'); ob.select_set(False)
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'; leg='leg.L' if side>0 else 'leg.R'
    plate('Knee bevel frame',[(side*.12,-.72),(side*.20,-.64),(side*.50,-.64),(side*.61,-.73),(side*.60,-.95),(side*.51,-1.00),(side*.18,-.98),(side*.12,-.91)],-.46,-.32,'primary',leg,.045)
    plate('Knee inset panel',[(side*.22,-.72),(side*.49,-.72),(side*.54,-.78),(side*.53,-.90),(side*.22,-.90)],-.485,-.45,'secondary',leg,.02)
    box('Shoulder socket',(side*.66,0,.34),(.30,.47,.32),'secondary',arm,.07)
    box('Gauntlet side bevel',(side*1.13,-.02,-.24),(.14,.54,.30),'primary',arm,.065)
    box('Gauntlet side inset',(side*1.215,-.05,-.22),(.025,.25,.14),'secondary',arm,.015)

# Rear pack bezel and lower armor reinforce the compact framed silhouette.
box('Backpack frame top',(0,.70,.38),(.66,.08,.09),'primary','torso',.025)
for side in [-1,1]:
    box('Backpack frame side',(side*.32,.68,.19),(.09,.10,.38),'primary','torso',.025)
    leg='leg.L' if side>0 else 'leg.R'
    plate('Boot upper panel',[(side*.10,-1.43),(side*.15,-1.30),(side*.22,-1.24),(side*.55,-1.24),(side*.64,-1.31),(side*.68,-1.43)],-.665,-.62,'primary',leg,.025)

# Volumetric tapered shells: depth narrows toward the wrist and shoulder rim.
def rounded_shell(name, rings, zone, bone):
    vertices=[]; faces=[]; n=16
    for z,cx,rx,ry,cy in rings:
        for i in range(n):
            a=2*math.pi*i/n
            vertices.append((cx+rx*math.cos(a),cy+ry*math.sin(a),z))
    for j in range(len(rings)-1):
        for i in range(n):
            a=j*n+i; b=j*n+(i+1)%n; faces.append((a,b,b+n,a+n))
    faces.extend([tuple(reversed(range(n))),tuple((len(rings)-1)*n+i for i in range(n))])
    mesh=bpy.data.meshes.new(name); mesh.from_pydata(vertices,[],faces); mesh.update()
    ob=bpy.data.objects.new(name,mesh); bpy.context.collection.objects.link(ob)
    bpy.context.view_layer.objects.active=ob; ob.select_set(True)
    mod=ob.modifiers.new('Soft transitions','BEVEL'); mod.width=.035; mod.segments=3
    bpy.ops.object.modifier_apply(modifier=mod.name)
    for f in ob.data.polygons: f.use_smooth=True
    finish(ob,name,zone,bone); ob.select_set(False)
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    rounded_shell('Tapered gauntlet volume',[(-.48,side*.88,.22,.30,0),(-.38,side*.88,.29,.40,0),(-.16,side*.87,.30,.40,0),(-.07,side*.86,.22,.30,0)],'primary',arm)
    # Angular outer shell below replaces the rounded shoulder volume.
    plate('Rear broad waist skirt',[(side*.13,-.34),(side*.49,-.32),(side*.58,-.46),(side*.55,-.64),(side*.43,-.71),(side*.14,-.67)],.51,.39,'primary','root',.05)
# Layered jaw bridges the visor frame to the side helmet.
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    plate('Jaw side bridge',[(side*.26,.59),(side*.43,.71),(side*.52,.69),(side*.49,.55),(side*.33,.48),(side*.23,.48)],-.46,-.28,'primary','head',.035)
    plate('Shoulder sloping rim',[(side*.49,.39),(side*.58,.54),(side*.77,.60),(side*1.02,.51),(side*1.13,.41),(side*1.08,.34),(side*.77,.43),(side*.60,.31)],-.42,-.34,'secondary',arm,.04)
    plate('Forearm cuff transition',[(side*.64,-.27),(side*.73,-.23),(side*1.04,-.24),(side*1.12,-.31),(side*1.09,-.41),(side*.71,-.42)],-.54,-.48,'secondary',arm,.035)
    plate('Rear center hanging skirt',[(side*.02,-.37),(side*.17,-.37),(side*.20,-.68),(side*.15,-.73),(side*.02,-.73)],.54,.46,'secondary','root',.03)
    plate('Rear thigh rim',[(side*.14,-.62),(side*.21,-.54),(side*.51,-.55),(side*.61,-.64),(side*.59,-.84),(side*.51,-.90),(side*.18,-.89),(side*.13,-.82)],.46,.38,'secondary',leg,.04)
# Helmet cheek shells are extruded from side-profile contours (Y,Z).
def side_profile(name, yz, xinner, xouter, zone, bone):
    verts=[(x,y,z) for x in (xinner,xouter) for y,z in yz]
    n=len(yz); faces=[tuple(reversed(range(n))),tuple(range(n,n*2))]
    faces += [(i,(i+1)%n,(i+1)%n+n,i+n) for i in range(n)]
    mesh=bpy.data.meshes.new(name); mesh.from_pydata(verts,[],faces); mesh.update()
    ob=bpy.data.objects.new(name,mesh); bpy.context.collection.objects.link(ob)
    bpy.context.view_layer.objects.active=ob; ob.select_set(True)
    mod=ob.modifiers.new('Rounded plate rim','BEVEL'); mod.width=.026; mod.segments=3
    bpy.ops.object.modifier_apply(modifier=mod.name)
    finish(ob,name,zone,bone); ob.select_set(False)
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'; leg='leg.L' if side>0 else 'leg.R'
    side_profile('Helmet side cheek', [(-.43,.86),(-.34,1.03),(-.12,1.08),(.18,1.02),(.32,.91),(.29,.70),(.17,.62),(-.13,.60),(-.32,.67)],side*.50,side*.61,'secondary','head')
    side_profile('Helmet side inset', [(-.21,.91),(-.13,.98),(.14,.94),(.21,.87),(.18,.75),(-.16,.74),(-.24,.79)],side*.61,side*.625,'accent','head')
    side_profile('Jaw side contour',[(-.49,.74),(-.34,.71),(-.18,.62),(.08,.62),(.15,.54),(-.10,.48),(-.36,.51),(-.49,.59)],side*.30,side*.48,'primary','head')
    plate('Upper arm inset',[(side*.64,.23),(side*.72,.27),(side*.90,.22),(side*.93,.07),(side*.87,.01),(side*.68,.02)],-.32,-.29,'primary',arm,.025)
    plate('Gauntlet face layer',[(side*.66,-.15),(side*.75,-.09),(side*.98,-.10),(side*1.09,-.20),(side*1.08,-.35),(side*1.00,-.42),(side*.73,-.41),(side*.65,-.34)],-.55,-.48,'primary',arm,.04)
    plate('Rear leg bevel',[(side*.15,-.74),(side*.21,-.67),(side*.51,-.67),(side*.60,-.74),(side*.58,-.94),(side*.51,-.99),(side*.19,-.97),(side*.14,-.91)],.49,.42,'primary',leg,.04)
# Angled side brow and layered calf contours continue the helmet and leg profiles.
for side in [-1,1]:
    leg='leg.L' if side>0 else 'leg.R'
    side_profile('Brow side projection',[(-.58,.92),(-.51,1.05),(-.36,1.13),(-.24,1.12),(-.34,1.01),(-.44,.93)],side*.25,side*.49,'primary','head')
    plate('Rear skirt outer rim',[(side*.14,-.37),(side*.48,-.35),(side*.57,-.47),(side*.55,-.62),(side*.45,-.69),(side*.16,-.67)],.56,.49,'secondary','root',.035)
    plate('Rear calf contoured armor',[(side*.16,-1.00),(side*.22,-.93),(side*.53,-.93),(side*.61,-1.02),(side*.60,-1.19),(side*.52,-1.26),(side*.20,-1.25),(side*.15,-1.18)],.49,.41,'primary',leg,.05)
# Recessed rear skirt panel and shaped side calf layer.
for side in [-1,1]:
    leg='leg.L' if side>0 else 'leg.R'
    plate('Rear skirt inset',[(side*.23,-.42),(side*.42,-.41),(side*.48,-.50),(side*.46,-.59),(side*.40,-.63),(side*.24,-.61)],.59,.55,'primary','root',.025)
    side_profile('Calf side contour',[(-.37,-.98),(-.23,-.90),(.18,-.91),(.35,-1.01),(.33,-1.18),(.21,-1.26),(-.24,-1.24),(-.37,-1.16)],side*.51,side*.66,'secondary',leg)

# Closed armored fists and overlapping profile panels.
for side in [-1, 1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    plate('Enclosed fist silhouette',[(side*.63,-.52),(side*.71,-.48),(side*1.05,-.49),(side*1.13,-.58),(side*1.10,-.75),(side*1.00,-.82),(side*.71,-.80),(side*.62,-.71)],-.30,.29,'secondary',arm,.055)
    plate('Fist knuckle shield',[(side*.69,-.58),(side*.76,-.53),(side*1.02,-.54),(side*1.09,-.60),(side*1.06,-.70),(side*.99,-.75),(side*.73,-.74),(side*.67,-.69)],-.36,-.29,'accent',arm,.035)
    box('Folded armored thumb',(side*.67,-.38,-.66),(.19,.16,.20),'secondary',arm,.045,rot=(0,side*.20,side*.28))
    for dx in [-.105,-.035,.035,.105]:
        box('Closed knuckle',(side*.87+dx,-.395,-.64),(.065,.08,.12),'primary',arm,.018)
    side_profile('Helmet sweeping side crown',[(-.52,1.02),(-.43,1.16),(-.23,1.27),(.02,1.29),(.26,1.22),(.39,1.09),(.41,.97),(.33,.99),(.22,1.10),(.03,1.16),(-.20,1.15),(-.39,1.05)],side*.38,side*.49,'primary','head')
    plate('Rear hanging skirt extension',[(side*.16,-.38),(side*.49,-.36),(side*.61,-.48),(side*.60,-.70),(side*.49,-.79),(side*.17,-.76)],.62,.52,'secondary','root',.045)
    plate('Rear skirt inset face',[(side*.23,-.45),(side*.46,-.44),(side*.53,-.52),(side*.53,-.66),(side*.46,-.70),(side*.23,-.69)],.65,.61,'primary','root',.025)
    side_profile('Outer thigh mass',[(-.37,-.60),(-.24,-.49),(.23,-.49),(.40,-.60),(.42,-.83),(.27,-.92),(-.27,-.91),(-.40,-.81)],side*.48,side*.68,'secondary',leg)
    side_profile('Outer lower leg mass',[(-.37,-.98),(-.25,-.89),(.21,-.90),(.39,-1.01),(.40,-1.19),(.25,-1.27),(-.28,-1.26),(-.40,-1.17)],side*.55,side*.72,'primary',leg)


# Broad chamfered pauldrons, a sculpted brow and distinct thigh/boot armor.
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    plate('Angular pauldron silhouette',[(side*.48,.42),(side*.56,.62),(side*.72,.72),(side*1.08,.63),(side*1.29,.41),(side*1.25,.32),(side*1.10,.31),(side*.81,.42),(side*.58,.31)],-.42,.36,'secondary',arm,.028)
    plate('Angular pauldron face',[(side*.53,.46),(side*.61,.60),(side*.73,.66),(side*1.05,.58),(side*1.21,.42),(side*1.16,.38),(side*.84,.48),(side*.62,.37)],-.46,-.41,'primary',arm,.025)
    # One continuous brow plate is created below.
    plate('Thigh forward shield',[(side*.11,-.63),(side*.19,-.55),(side*.50,-.56),(side*.61,-.67),(side*.62,-.90),(side*.54,-.98),(side*.18,-.96),(side*.11,-.88)],-.52,-.43,'primary',leg,.035)
    plate('Thigh recessed vent border',[(side*.22,-.72),(side*.48,-.72),(side*.54,-.78),(side*.53,-.91),(side*.23,-.91)],-.55,-.51,'accent',leg,.018)
    plate('Thigh inset',[(side*.26,-.76),(side*.46,-.76),(side*.49,-.80),(side*.48,-.87),(side*.26,-.87)],-.57,-.55,'secondary',leg,.012)
    plate('Boot squared front rim',[(side*.00,-1.47),(side*.07,-1.27),(side*.18,-1.18),(side*.60,-1.18),(side*.72,-1.28),(side*.79,-1.47)],-.84,-.75,'primary',leg,.035)
    plate('Boot recessed face',[(side*.15,-1.46),(side*.19,-1.34),(side*.58,-1.34),(side*.64,-1.46)],-.87,-.83,'accent',leg,.012)
    for z in [-1.38,-1.41,-1.44]:
        box('Boot vent grille',(side*.395,-.888,z),(.34,.018,.012),'secondary',leg,.003)


# Continuous faceplate spans both temples and creates the concept's low V brow.
plate('Unified angular brow',[(-.51,1.08),(-.42,1.20),(-.24,1.27),(0,1.30),(.24,1.27),(.42,1.20),(.51,1.08),(.47,1.00),(.34,1.02),(0,.90),(-.34,1.02),(-.47,1.00)],-.49,-.40,'primary','head',.022)
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    side_profile('Helmet profile rear crown',[(-.27,1.25),(.03,1.32),(.29,1.27),(.46,1.13),(.50,.98),(.46,.86),(.36,.89),(.31,1.05),(.19,1.15),(-.05,1.20),(-.27,1.17)],side*.39,side*.49,'secondary','head')
    side_profile('Deep shoulder upper shell',[(-.39,.47),(-.34,.60),(-.15,.68),(.19,.67),(.36,.57),(.39,.45),(.29,.39),(-.28,.39)],side*.77,side*1.12,'primary',arm)
    plate('Rear skirt central hanging plate',[(side*.01,-.39),(side*.18,-.39),(side*.20,-.72),(side*.15,-.80),(side*.01,-.80)],.68,.59,'primary','root',.025)
    side_profile('Boot sloped upper profile',[(-.78,-1.46),(-.73,-1.29),(-.54,-1.18),(-.18,-1.17),(.15,-1.23),(.40,-1.32),(.46,-1.46)],side*.17,side*.60,'primary',leg)


# Broad rear and lower-leg armor replaces narrow, box-like silhouettes.
for side in [-1,1]:
    leg='leg.L' if side>0 else 'leg.R'
    plate('Rear outer hip flare',[(side*.19,-.38),(side*.49,-.35),(side*.66,-.48),(side*.69,-.67),(side*.55,-.75),(side*.22,-.69)],.60,.49,'secondary','root',.035)
    plate('Rear thigh shroud',[(side*.13,-.61),(side*.23,-.54),(side*.54,-.56),(side*.68,-.69),(side*.68,-.90),(side*.58,-.99),(side*.19,-.96),(side*.12,-.86)],.53,.43,'primary',leg,.04)
    plate('Rear thigh recess',[(side*.23,-.72),(side*.49,-.72),(side*.55,-.78),(side*.54,-.92),(side*.24,-.92)],.56,.52,'accent',leg,.018)
    side_profile('Shin broad tapered side',[(-.44,-.99),(-.26,-.90),(.16,-.91),(.35,-1.02),(.34,-1.20),(.19,-1.28),(-.28,-1.27),(-.44,-1.17)],side*.60,side*.72,'secondary',leg)
    plate('Outer ankle guard',[(side*.52,-1.07),(side*.68,-1.07),(side*.75,-1.16),(side*.72,-1.29),(side*.58,-1.30),(side*.52,-1.23)],-.29,.23,'primary',leg,.03)

# Broader sloping shoulder caps and deeper rear leg surfaces.
for side in [-1,1]:
    arm='arm.L' if side>0 else 'arm.R'; leg='leg.L' if side>0 else 'leg.R'
    plate('Pauldron sloped top',[(side*.49,.49),(side*.60,.68),(side*.76,.76),(side*1.10,.65),(side*1.28,.44),(side*1.19,.38),(side*.84,.50),(side*.60,.39)],-.49,-.42,'primary',arm,.035)
    side_profile('Helmet upper swept shell',[(-.55,1.03),(-.44,1.18),(-.21,1.28),(.06,1.30),(.30,1.22),(.44,1.08),(.45,.99),(.37,1.00),(.26,1.11),(.05,1.19),(-.18,1.18),(-.42,1.06)],side*.39,side*.50,'primary','head')
    plate('Rear thigh framed inset',[(side*.18,-.67),(side*.25,-.60),(side*.51,-.61),(side*.62,-.71),(side*.61,-.92),(side*.54,-.97),(side*.20,-.95)],.58,.52,'secondary',leg,.035)
    plate('Rear thigh dark recess',[(side*.26,-.76),(side*.49,-.76),(side*.53,-.81),(side*.52,-.91),(side*.27,-.91)],.61,.57,'accent',leg,.015)
    plate('Rear boot upper band',[(side*.12,-1.27),(side*.19,-1.18),(side*.56,-1.18),(side*.65,-1.27),(side*.68,-1.37),(side*.10,-1.37)],.56,.45,'primary',leg,.035)

# Rear skirt plates sit lower and taper toward their bottom edges, exposing the thighs.
for side in [-1,1]:
    leg='leg.L' if side>0 else 'leg.R'
    plate('Rear skirt broad tapered face',[(side*.19,-.38),(side*.46,-.37),(side*.54,-.47),(side*.50,-.67),(side*.43,-.73),(side*.20,-.69)],.69,.63,'primary','root',.03)
    plate('Rear skirt face inset',[(side*.24,-.44),(side*.43,-.43),(side*.48,-.49),(side*.45,-.62),(side*.41,-.66),(side*.24,-.63)],.715,.68,'secondary','root',.02)
    side_profile('Shoulder side sloping shell',[(-.41,.43),(-.34,.59),(-.15,.70),(.18,.69),(.36,.57),(.40,.43),(.30,.37),(-.28,.37)],side*.78,side*1.10,'primary','arm.L' if side>0 else 'arm.R')

# Replace accumulated rear skirt overlays with three distinct hanging armor plates.
for obj in list(rig.children):
    if obj.name.startswith(('Rear upper hip armor','Rear skirt','Rear broad waist skirt','Rear center hanging skirt','Rear hanging skirt','Rear outer hip flare','Rear waist armor')):
        bpy.data.objects.remove(obj, do_unlink=True)
for side in [-1,1]:
    plate('Rear separate side skirt',[(side*.20,-.34),(side*.48,-.33),(side*.57,-.44),(side*.54,-.63),(side*.46,-.70),(side*.20,-.66)],.57,.43,'primary','root',.035)
    plate('Rear separate side inset',[(side*.25,-.41),(side*.44,-.40),(side*.49,-.46),(side*.47,-.59),(side*.42,-.63),(side*.25,-.60)],.60,.56,'secondary','root',.02)
plate('Rear central skirt',[( -.15,-.35),(.15,-.35),(.17,-.69),(.11,-.76),(-.11,-.76),(-.17,-.69)],.61,.46,'primary','root',.03)

# A deeper three-piece rear skirt with a visible secondary edge and gaps between plates.
for obj in list(rig.children):
    if obj.name.startswith(('Rear separate side skirt','Rear separate side inset','Rear central skirt')):
        bpy.data.objects.remove(obj, do_unlink=True)
for side in [-1,1]:
    plate('Rear skirt backing',[(side*.19,-.34),(side*.49,-.33),(side*.61,-.46),(side*.58,-.69),(side*.49,-.76),(side*.19,-.71)],.61,.42,'secondary','root',.03)
    plate('Rear skirt outer shell',[(side*.23,-.39),(side*.46,-.38),(side*.55,-.48),(side*.52,-.64),(side*.46,-.70),(side*.23,-.66)],.68,.59,'primary','root',.03)
    side_profile('Helmet streamlined side crest',[(-.54,1.02),(-.42,1.17),(-.22,1.27),(.05,1.30),(.28,1.23),(.43,1.10),(.45,1.02),(.36,1.02),(.25,1.13),(.04,1.20),(-.19,1.19),(-.42,1.07)],side*.43,side*.52,'primary','head')
    plate('Broad pauldron face',[(side*.52,.49),(side*.61,.65),(side*.77,.71),(side*1.08,.61),(side*1.23,.44),(side*1.17,.39),(side*.84,.50),(side*.62,.39)],-.52,-.45,'primary','arm.L' if side>0 else 'arm.R',.025)
    leg='leg.L' if side>0 else 'leg.R'
    plate('Boot squared armor face',[(side*.03,-1.47),(side*.09,-1.30),(side*.19,-1.22),(side*.59,-1.22),(side*.69,-1.31),(side*.75,-1.47)],-.90,-.84,'primary',leg,.025)
    plate('Boot lower dark vent',[(side*.16,-1.46),(side*.19,-1.36),(side*.58,-1.36),(side*.63,-1.46)],-.93,-.89,'accent',leg,.01)
    for z in [-1.39,-1.42,-1.45]:
        box('Boot recessed grille',(side*.40,-.945,z),(.32,.018,.012),'secondary',leg,.003)
plate('Rear skirt center backing',[(-.18,-.36),(.18,-.36),(.19,-.70),(.13,-.78),(-.13,-.78),(-.19,-.70)],.63,.44,'secondary','root',.03)
plate('Rear skirt center armor',[(-.13,-.40),(.13,-.40),(.14,-.67),(.10,-.72),(-.10,-.72),(-.14,-.67)],.70,.62,'primary','root',.025)

# The shell itself provides the rear surface; remove the redundant intersecting overlay.
rear_overlay = bpy.data.objects.get('Rear shell panel')
if rear_overlay:
    bpy.data.objects.remove(rear_overlay, do_unlink=True)

# Refine the large side masses against the turnaround.
for side in (-1, 1):
    arm='arm.L' if side>0 else 'arm.R'
    leg='leg.L' if side>0 else 'leg.R'
    side_profile('Helmet rear contour v33',[(-.34,1.18),(-.12,1.29),(.16,1.28),(.40,1.15),(.48,.98),(.45,.83),(.34,.72),(.24,.76),(.30,.91),(.25,1.08),(.09,1.17),(-.15,1.19)],side*.47,side*.55,'primary','head')
    side_profile('Pauldron deep cap v33',[(-.43,.43),(-.34,.61),(-.13,.72),(.16,.70),(.37,.57),(.43,.40),(.32,.33),(.11,.37),(-.23,.36)],side*.82,side*1.16,'primary',arm)
    side_profile('Gauntlet broad side v33',[(-.43,-.10),(-.30,-.03),(.25,-.04),(.41,-.16),(.42,-.39),(.29,-.48),(-.31,-.47),(-.43,-.38)],side*1.02,side*1.20,'primary',arm)
    side_profile('Gauntlet inset v33',[(-.23,-.15),(-.15,-.10),(.16,-.11),(.23,-.17),(.22,-.30),(-.22,-.30)],side*1.20,side*1.22,'secondary',arm)
    side_profile('Lower leg tapered side v33',[(-.39,-.94),(-.27,-.87),(.13,-.88),(.32,-1.00),(.30,-1.19),(.17,-1.26),(-.28,-1.25),(-.40,-1.16)],side*.64,side*.74,'primary',leg)

# Splay the armour around the shoulder and hip pivots to match the wide stance.
from mathutils import Matrix
for s in [-1, 1]:
    for group, pivot, angle in [
        ('arm.L' if s > 0 else 'arm.R', (s*.62, 0, .45), -s*.26),
        ('leg.L' if s > 0 else 'leg.R', (s*.34, 0, -.32), -s*.14),
    ]:
        pivot = Vector(pivot)
        transform = Matrix.Translation(pivot) @ Matrix.Rotation(angle, 4, 'Y') @ Matrix.Translation(-pivot)
        for obj in list(rig.children):
            if obj.type == 'MESH' and group in obj.vertex_groups:
                if obj.name.startswith(('Foot', 'Toe', 'Front toe')):
                    center = sum((obj.matrix_world @ v.co for v in obj.data.vertices), Vector()) / len(obj.data.vertices)
                    obj.matrix_world = Matrix.Translation((transform @ center) - center) @ obj.matrix_world
                else:
                    obj.matrix_world = transform @ obj.matrix_world
# Extend the weighted legs about their hip pivot and move the rest tails accordingly.
for obj in list(rig.children):
    if obj.type == 'MESH' and any(g.name in ('leg.L','leg.R') for g in obj.vertex_groups):
        m=obj.matrix_world.copy(); inv=m.inverted()
        for v in obj.data.vertices:
            q=m @ v.co; q.z=-.32+(q.z+.32)*1.12; v.co=inv @ q
bpy.context.view_layer.objects.active=rig; rig.select_set(True)
bpy.ops.object.mode_set(mode='EDIT')
for name in ('leg.L','leg.R'):
    b=rig.data.edit_bones[name]; b.tail.z=-.32+(b.tail.z+.32)*1.12
bpy.ops.object.mode_set(mode='OBJECT'); rig.select_set(False)
# Existing clip names and armature are preserved.
exec(source[source.index("# animations as NLA tracks"):source.index("# Transparent stills")])
# Place the approved source board on three reference planes, excluded from export.
for name,loc,rotation in [('front',(0,1.5,0),(math.pi/2,0,0)),('side',(-2,0,0),(math.pi/2,0,math.pi/2)),('back',(0,-1.5,0),(math.pi/2,0,math.pi))]:
    img=bpy.data.images.load(os.path.join(out,'default-reference-'+name+'-v3.png'),check_existing=True)
    bpy.ops.object.empty_add(type='IMAGE',location=loc,rotation=rotation)
    ref=bpy.context.object; ref.name=name.title()+' reference'; ref.data=img
    ref.empty_display_size=3.1*img.size[0]/img.size[1]; ref.color[3]=.5; ref.hide_render=True
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out,'mech_default-draft-v33.blend'))
exec(source[source.index("# Transparent stills"):].replace("('chase',(0,28,6))","('rearquarter',(6,8,1))").replace("variant+'-'+name+'-v1.png'","variant+'-'+name+'.png'").replace("(0,-8,1)","(0,-8,0)").replace("(8,0,1)","(8,-1.5,.7)").replace("(0,8,1)","(0,8,0)").replace("(6,-8,3)","(-6,-8,1.2)").replace("(6,8,1)","(6,8,1.2)"))
